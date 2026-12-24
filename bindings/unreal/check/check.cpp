// What the plugin does without Unreal: LilyFrameView.h and LilyFrameKeys.h with the real library. A thread stands for Unreal's
// render thread. Built and run by check.sh: check <library> <bindings/page> <a copy of bindings/examples> <frog, or ""> <pictures>

#include "LilyFrameKeys.h"

#include <cstddef>
#include <cstdio>
#include <cstring>
#include <dlfcn.h>
#include <fstream>
#include <pthread.h>
#include <sstream>
#include <stdexcept>

#include "../../c/check_site.h"

using namespace std::chrono_literals;

// The header this was written for.
static_assert(sizeof(lfe_source) == 24 && offsetof(lfe_library_options, page_host) == 32 && sizeof(lfe_library_options) == 64);
static_assert(sizeof(lfe_view_options) == 88 && sizeof(lfe_event) == 32 && sizeof(lfe_frame) == 208 && LFE_EVENT_ADDRESS == 17);

/** (A busy machine is slow, not wrong.) */
static constexpr auto Patience = 60s;

static std::atomic<int> Checks;
static std::atomic<int> Failures;

static void Expect(bool bGood, const char* What, int Line)
{
	++Checks;
	if (!bGood)
	{
		++Failures;
		std::printf("  line %d: %s\n", Line, What);
	}
}
#define EXPECT(...) Expect(static_cast<bool>(__VA_ARGS__), #__VA_ARGS__, __LINE__)

static void Well(const FLilyFrameError& Error, const char* What, int Line)
{
	Expect(!Error, (What + std::string(": ") + Error.Text).c_str(), Line);
}
#define WELL(Call) Well((Call), #Call, __LINE__)

/** The render thread and its texture: it reads a picture late, where the library keeps it, and then gives it back. */
class FRenderer
{
public:
	explicit FRenderer(const FLilyFrameLibrary& InLibrary) : Library(InLibrary), Thread([this] { Run(); }) {}

	~FRenderer()
	{
		Give({});
		Thread.join();
	}

	/** A frame without pixels ends the thread. */
	void Give(const lfe_frame& Frame)
	{
		const std::lock_guard Lock(Mutex);
		Frames.push_back(Frame);
		Changed.notify_all();
	}

	/** The texture, once all that was given is drawn. */
	std::vector<uint8_t> Texture()
	{
		std::unique_lock Lock(Mutex);
		Changed.wait(Lock, [this] { return Frames.empty(); });
		return Pixels;
	}

	std::atomic<int> Refused = 0;

private:
	void Run()
	{
		std::unique_lock Lock(Mutex);
		for (;;)
		{
			Changed.wait(Lock, [this] { return !Frames.empty(); });
			const lfe_frame Frame = Frames.front();
			if (!Frame.pixels)
			{
				return;
			}
			Lock.unlock();
			std::this_thread::sleep_for(3ms);
			if (Width != Frame.width || Pixels.size() != size_t(Frame.width) * Frame.height * 4)
			{
				Width = Frame.width;
				Pixels.assign(size_t(Width) * Frame.height * 4, 0);
			}
			for (uint32_t Index = 0; Index < Frame.dirty_count; ++Index)
			{
				const lfe_rect& Rect = Frame.dirty[Index];
				for (uint32_t Y = Rect.y; Y < Rect.y + Rect.height; ++Y)
				{
					std::memcpy(&Pixels[(size_t(Y) * Width + Rect.x) * 4], Frame.pixels + size_t(Y) * Frame.stride + size_t(Rect.x) * 4, size_t(Rect.width) * 4);
				}
			}
			Refused += Library.view_release(Frame.token) != LFE_OK;
			Lock.lock();
			Frames.pop_front();
			Changed.notify_all();
		}
	}

	const FLilyFrameLibrary& Library;
	std::mutex Mutex;
	std::condition_variable Changed;
	std::deque<lfe_frame> Frames;
	std::vector<uint8_t> Pixels;
	uint32_t Width = 0;
	std::thread Thread;
};

/** The game thread: it does something only once it is woken, or at the time the page asked for. */
class FGame
{
public:
	FGame(const FLilyFrameLibrary& InLibrary, bool bInThreaded, uint32_t Width = 480, uint32_t Height = 400, uint32_t Flags = 0)
		: bThreaded(bInThreaded), Renderer(InLibrary)
	{
		lfe_view_options Options = {};
		Options.flags = Flags | (bThreaded ? LFE_VIEW_THREADED : 0);
		Options.width = Width;
		Options.height = Height;
		Options.scale = 1;
		FLilyFrameError Error;
		View = FLilyFrameView::Create(InLibrary, Options, [this] {
			const std::lock_guard Lock(Mutex);
			bWoken = true;
			++Wakes;
			bElsewhere = bElsewhere || std::this_thread::get_id() != Own;
			Woken.notify_all();
		}, Error);
		WELL(Error);
	}

	/** Runs until the page says something of this kind that holds Part, and passes over what it said before. What it said, or "nothing". */
	std::string Until(uint32_t Kind, const std::string& Part = {})
	{
		const auto End = std::chrono::steady_clock::now() + Patience;
		for (;;)
		{
			while (!Said.empty())
			{
				const auto [Told, Text] = std::move(Said.front());
				Said.pop_front();
				if (Told == Kind && Text.find(Part) != std::string::npos)
				{
					return Text;
				}
			}
			if (std::chrono::steady_clock::now() > End)
			{
				return "nothing";
			}
			Turn();
		}
	}

	/** Runs until this is so. False when it never is. */
	bool Until(const std::function<bool()>& IsSo)
	{
		const auto End = std::chrono::steady_clock::now() + Patience;
		while (!IsSo())
		{
			if (std::chrono::steady_clock::now() > End)
			{
				return false;
			}
			Turn();
		}
		return true;
	}

	/** Runs until a picture of this size came. */
	bool UntilPicture(uint32_t Width, uint32_t Height)
	{
		return Until([&] { return Last.width == Width && Last.height == Height; });
	}

	/** Runs until the page rests. */
	void Rest()
	{
		while (Turn())
		{
		}
	}

	/** Runs until the picture has this colour, 0xRRGGBB, at a point; its last one is told when it never does. */
	void UntilColour(uint32_t X, uint32_t Y, uint32_t Colour, int Line)
	{
		uint32_t Seen = 0;
		const bool bSeen = Until([&] {
			const std::vector<uint8_t> Texture = Renderer.Texture();
			const size_t At = (size_t(Y) * Last.width + X) * 4;
			Seen = At + 4 <= Texture.size() ? uint32_t(Texture[At + 2] << 16 | Texture[At + 1] << 8 | Texture[At]) : 0;
			return Seen == Colour;
		});
		Expect(bSeen, ("the colour there is " + std::to_string(Seen) + ", not " + std::to_string(Colour)).c_str(), Line);
	}

	/** Calls a function of the page's: its answer, or "error: " and why there is none. */
	std::string Call(const std::string& Name, const std::string& Arguments = {})
	{
		return Answered([&](const FLilyFrameView::FThen& Then, FLilyFrameError& Refused) { View->Call(Name, Arguments, Then, Refused); });
	}

	/** Runs a script in the page of the web there: its last value, as Call says it. */
	std::string Run(const std::string& Script, const std::string& Origin = {})
	{
		return Answered([&](const FLilyFrameView::FThen& Then, FLilyFrameError& Refused) { View->RunScript(Script, Origin, Then, Refused); });
	}

	template <class FAsk>
	std::string Answered(FAsk Ask)
	{
		std::string Answer;
		FLilyFrameError Refused;
		Ask([&](const std::string& Json, const FLilyFrameError& Error) { Answer = Error ? "error: " + Error.Text : Json; }, Refused);
		if (Refused)
		{
			return "error: " + Refused.Text;
		}
		Until([&] { return !Answer.empty(); });
		return Answer;
	}

	/** Keeps the picture in a .bmp file. */
	void Save(const std::string& File)
	{
		const std::vector<uint8_t> Texture = Renderer.Texture();
		const uint32_t Size = uint32_t(Texture.size());
		// (A negative height says that the top row is the first.)
		const uint32_t Numbers[] = { 54 + Size, 0, 54, 40, Last.width, 0u - Last.height, 1 | 32u << 16, 0, Size, 0, 0, 0, 0 };
		std::ofstream To(File, std::ios::binary);
		To.write("BM", 2).write(reinterpret_cast<const char*>(Numbers), sizeof(Numbers)).write(reinterpret_cast<const char*>(Texture.data()), Size);
		EXPECT(To.good());
	}

	void Click(float X, float Y)
	{
		WELL(View->Pointer(LFE_POINTER_MOVE, X, Y, 0, 0));
		WELL(View->Pointer(LFE_POINTER_DOWN, X, Y, LFE_BUTTON_LEFT, 0));
		WELL(View->Pointer(LFE_POINTER_UP, X, Y, LFE_BUTTON_LEFT, 0));
	}

	const bool bThreaded;
	FRenderer Renderer;
	std::unique_ptr<FLilyFrameView> View;
	lfe_frame Last = {};
	/** The value of the last address: 1 back, 2 forward. */
	int32_t Ways = 0;
	std::atomic<int> Wakes = 0;
	std::atomic<bool> bElsewhere = false;

private:
	/** False when nothing woke it for half a second. */
	bool Turn()
	{
		const bool bIdle = !bLate && Next < 0;
		bool bRan = true;
		{
			std::unique_lock Lock(Mutex);
			bRan = Woken.wait_for(Lock, bLate ? 1ms : bIdle ? 500ms : std::chrono::milliseconds(int(Next * 1000)), [this] { return bWoken; }) || !bIdle;
			bWoken = false;
		}
		Next = -1;
		if (bThreaded)
		{
			Next = View->Serve(64) ? 0 : -1;
		}
		else
		{
			WELL(View->Update(Next));
		}
		lfe_event Event;
		std::string Text;
		while (View->Poll(Event, Text))
		{
			Said.emplace_back(Event.kind, Text);
			Ways = Event.kind == LFE_EVENT_ADDRESS ? Event.value : Ways;
		}
		lfe_frame Frame;
		const FLilyFrameError Error = View->Acquire(Last.number, Frame);
		bLate = Error.Status == LFE_TOO_MANY;
		EXPECT(!Error || bLate);
		if (Frame.token)
		{
			Last = Frame;
			Renderer.Give(Frame);
		}
		return bRan;
	}

	std::deque<std::pair<uint32_t, std::string>> Said;
	const std::thread::id Own = std::this_thread::get_id();
	std::mutex Mutex;
	std::condition_variable Woken;
	bool bWoken = false;
	bool bLate = false;
	double Next = -1;
};

static void Page(const FLilyFrameLibrary& Library, const std::string& Folder, bool bThreaded)
{
	std::printf("the page, %s\n", bThreaded ? "on a thread of its own" : "on the game thread");
	FGame Game(Library, bThreaded);
	if (!Game.View)
	{
		return;
	}
	FLilyFrameView& View = *Game.View;
	WELL(bThreaded ? View.LoadFolder(Folder, "index.html") : View.LoadFile(Folder + "/index.html"));
	WELL(View.Post("{\"host\": \"a check\"}"));
	EXPECT(Game.Until(LFE_EVENT_LOADED, "LilyFrame anywhere") != "nothing");
	EXPECT(Game.Until(LFE_EVENT_MESSAGE, "\"ready\"") != "nothing");
	EXPECT(Game.UntilPicture(480, 400));
	const uint64_t First = Game.Last.number;

	Game.Click(100, 130);
	EXPECT(Game.Until(LFE_EVENT_MESSAGE, "\"count\"") == "{\"kind\":\"count\",\"count\":1}");

	// The name, typed as Slate tells it: each key, then the text of it; the last sign has two units and no key.
	Game.Click(200, 180);
	WELL(View.Focus(true));
	FLilyFrameKeyboard Keyboard;
	const uint32_t KeyZ = Library.key_from_name("KeyZ"), KeyO = Library.key_from_name("KeyO"), KeyV = Library.key_from_name("KeyV");
	const uint32_t Enter = Library.key_from_name("Enter");
	WELL(Keyboard.Down(View, KeyZ, LFE_MOD_SHIFT, false, 'Z'));
	WELL(Keyboard.Typed(View, 'Z'));
	WELL(Keyboard.Up(View, KeyZ, LFE_MOD_SHIFT));
	WELL(Keyboard.Down(View, KeyO, 0, false, 'O'));
	WELL(Keyboard.Typed(View, 'o'));
	WELL(Keyboard.Down(View, KeyO, 0, true, 'O'));
	WELL(Keyboard.Typed(View, 0xEB));
	WELL(Keyboard.Up(View, KeyO, 0));
	WELL(Keyboard.Typed(View, 0xD83D));
	WELL(Keyboard.Typed(View, 0xDC38));
	EXPECT(Game.Until(LFE_EVENT_MESSAGE, "\"name\":\"Zo\xC3\xAB\xF0\x9F\x90\xB8\"") != "nothing");

	// A composition replaced by its text, a copy, a paste; Enter and the letters of the shortcuts type nothing.
	WELL(View.Compose("\xE3\x81\x82", 3, 3));
	WELL(View.Text("\xE4\xBA\x9C"));
	EXPECT(Game.Until(LFE_EVENT_MESSAGE, "\xF0\x9F\x90\xB8\xE4\xBA\x9C\"") != "nothing");
#ifdef __APPLE__
	const uint32_t Command = LFE_MOD_SUPER;
#else
	const uint32_t Command = LFE_MOD_CONTROL;
#endif
	for (const char Letter : { 'A', 'C' })
	{
		WELL(Keyboard.Down(View, Library.key_from_name(std::string(1, Letter).c_str()), Command, false, Letter));
		WELL(Keyboard.Typed(View, Letter - 'A' + 1));
	}
	EXPECT(Game.Until(LFE_EVENT_CLIPBOARD, "") == "Zo\xC3\xAB\xF0\x9F\x90\xB8\xE4\xBA\x9C");
	WELL(Keyboard.Down(View, Enter, 0, false, '\r'));
	WELL(Keyboard.Typed(View, '\r'));
	WELL(View.Clipboard("Ada"));
	WELL(Keyboard.Down(View, KeyV, Command, false, 'V'));
	WELL(Keyboard.Typed(View, 'v'));
	EXPECT(Game.Until(LFE_EVENT_MESSAGE, "\"name\"") == "{\"kind\":\"name\",\"name\":\"Ada\"}");

	WELL(View.Wheel(200, 270, 0, 1, LFE_WHEEL_NOTCHES, 0));
	WELL(View.Dark(true));
	WELL(View.Visible(false));
	WELL(View.Visible(true));
	WELL(View.Pointer(LFE_POINTER_LEAVE, 0, 0, 0, 0));
	EXPECT(View.HasSomethingAt(100, 130) && !View.HasSomethingAt(-5, 130));

	WELL(View.Resize(480, 400, 2));
	EXPECT(Game.UntilPicture(960, 800) && Game.Last.scale == 2 && Game.Last.number > First);
	Game.Click(100, 130);
	EXPECT(Game.Until(LFE_EVENT_MESSAGE, "\"count\":2") != "nothing");
	WELL(View.Pointer(LFE_POINTER_LEAVE, 0, 0, 0, 0));
	WELL(View.LoadFolder("/no/such/folder", "index.html"));
	EXPECT(Game.Until(LFE_EVENT_LOAD_FAILED, "/no/such/folder") != "nothing");

	// The regions alone, drawn late one after another, made the whole picture; the button's own colour is in it.
	const std::vector<uint8_t> Texture = Game.Renderer.Texture();
	EXPECT(Texture.size() == 960 * 800 * 4 && std::memcmp(&Texture[(264 * 960 + 116) * 4], "\xDE\x6F\x2F\xFF", 4) == 0);
	lfe_frame Whole;
	WELL(View.Acquire(0, Whole));
	EXPECT(Whole.token && (Whole.number != Game.Last.number || std::memcmp(Whole.pixels, Texture.data(), Texture.size()) == 0));

	// Four are held at most, and one of them outlives its view; the fifth is told as late.
	lfe_frame More[4] = {};
	for (int Index = 0; Index < 4; ++Index)
	{
		EXPECT(View.Acquire(0, More[Index]).Status == (Index < 3 ? LFE_OK : LFE_TOO_MANY));
	}
	EXPECT(More[3].token == 0);

	WELL(View.Destroy());
	const int Wakes = Game.Wakes;
	EXPECT(Wakes > 0 && Game.bElsewhere == bThreaded);
	WELL(View.Destroy());
	double Next;
	std::string Text;
	lfe_event Event;
	EXPECT(View.Resize(10, 10, 1).Status == LFE_INVALID_VIEW && View.Post("1").Status == LFE_INVALID_VIEW);
	EXPECT(View.Update(Next).Status != LFE_OK && !View.Poll(Event, Text) && !View.HasSomethingAt(1, 1) && !View.Serve(1));
	EXPECT(View.Acquire(0, More[3]).Status == LFE_INVALID_VIEW && !View.Text("a").Text.empty());
	EXPECT(Whole.pixels[size_t(Whole.stride) * Whole.height - 1] == 0xFF);
	for (const lfe_frame& Held : { Whole, More[0], More[1], More[2] })
	{
		EXPECT(Library.view_release(Held.token) == LFE_OK && Library.view_release(Held.token) == LFE_INVALID_ARGUMENT);
	}
	EXPECT(Game.Renderer.Refused == 0);
	std::this_thread::sleep_for(100ms);
	EXPECT(Game.Wakes == Wakes);
}

/** What a page that listens to its keys sees: a key with the text that Slate told after it, and a text it refused. */
static void Keys(const FLilyFrameLibrary& Library)
{
	std::printf("keys\n");
	FGame Game(Library, true);
	FLilyFrameView& View = *Game.View;
	WELL(View.LoadHtml("<body><input id=i autofocus><script>const i = document.getElementById('i'); i.focus();"
		"i.onkeydown = (e) => { if (e.key === '!') e.preventDefault(); lilyframe.postMessage(['down', e.code, e.key, e.repeat]); };"
		"i.onkeyup = (e) => lilyframe.postMessage(['up', e.code]); i.oninput = () => lilyframe.postMessage(['text', i.value]);"
		"lilyframe.onmessage = (m) => lilyframe.postMessage(['got', m.a]); lilyframe.postMessage('there')</script>"));
	WELL(View.Post("{\"a\": [1, null]}"));
	WELL(View.Focus(true));
	EXPECT(Game.Until(LFE_EVENT_MESSAGE, "there") != "nothing");
	EXPECT(Game.Until(LFE_EVENT_MESSAGE, "got") == "[\"got\",[1,null]]");

	// The French keyboard: A is written on the key of Q, and 1 is typed with Shift.
	FLilyFrameKeyboard Keyboard;
	WELL(Keyboard.Down(View, LilyFrameKey(Library, "A", 0x10, ELilyFrameKeyCodes::Windows), 0, false, 'A'));
	WELL(Keyboard.Typed(View, 'a'));
	EXPECT(Game.Until(LFE_EVENT_MESSAGE, "down") == "[\"down\",\"KeyQ\",\"a\",false]");
	EXPECT(Game.Until(LFE_EVENT_MESSAGE, "text") == "[\"text\",\"a\"]");
	// The page takes a key, and its text with it.
	WELL(Keyboard.Down(View, Library.key_from_name("Slash"), 0, false, '!'));
	WELL(Keyboard.Typed(View, '!'));
	// A dead key is told once it goes up, without a text; what it changes comes with the next key.
	WELL(Keyboard.Down(View, Library.key_from_name("BracketLeft"), 0, false, 0x8000005E));
	WELL(Keyboard.Up(View, Library.key_from_name("BracketLeft"), 0));
	WELL(Keyboard.Down(View, Library.key_from_name("KeyE"), 0, true, 'E'));
	WELL(Keyboard.Typed(View, 0xEA));
	EXPECT(Game.Until(LFE_EVENT_MESSAGE, "\"up\"") == "[\"up\",\"BracketLeft\"]");
	EXPECT(Game.Until(LFE_EVENT_MESSAGE, "text") == "[\"text\",\"a\xC3\xAA\"]");

	const auto Windows = [&](uint32_t Code, const char* Name) { return LilyFrameKey(Library, Name, Code, ELilyFrameKeyCodes::Windows); };
	const auto Mac = [&](uint32_t Code, const char* Name) { return LilyFrameKey(Library, Name, Code, ELilyFrameKeyCodes::Mac); };
	const auto Named = [&](const char* Name) { return LilyFrameKey(Library, Name, 0, ELilyFrameKeyCodes::None); };
	const auto Web = [&](const char* Name) { const uint32_t Key = Library.key_from_name(Name); EXPECT(Key != 0); return Key; };
	EXPECT(Windows(0x02, "Ampersand") == Web("Digit1") && Windows(0x0D, "Equals") == Web("Equal") && Windows(0x10, "A") == Web("KeyQ"));
	EXPECT(Windows(0x1B, "Dollar") == Web("BracketRight") && Windows(0x27, "M") == Web("Semicolon") && Windows(0x28, "") == Web("Quote"));
	EXPECT(Windows(0x29, "") == Web("Backquote") && Windows(0x2B, "") == Web("Backslash") && Windows(0x2C, "W") == Web("KeyZ"));
	EXPECT(Windows(0x35, "Exclamation") == Web("Slash") && Windows(0x56, "") == Web("IntlBackslash") && Windows(0x1C, "Enter") == Web("Enter"));
	EXPECT(Windows(0xE035, "Divide") == Web("NumpadDivide") && Windows(0xE04B, "Left") == Web("ArrowLeft"));
	EXPECT(Windows(0x52, "NumPadZero") == Web("Numpad0"));
	EXPECT(Mac(0x00, "A") == Web("KeyA") && Mac(0x01, "S") == Web("KeyS") && Mac(0x0B, "B") == Web("KeyB") && Mac(0x12, "Ampersand") == Web("Digit1"));
	EXPECT(Mac(0x18, "") == Web("Equal") && Mac(0x1D, "") == Web("Digit0") && Mac(0x21, "") == Web("BracketLeft") && Mac(0x27, "") == Web("Quote"));
	EXPECT(Mac(0x2A, "") == Web("Backslash") && Mac(0x2F, "") == Web("Period") && Mac(0x32, "") == Web("Backquote"));
	EXPECT(Mac(0x0A, "") == Web("IntlBackslash"));
	EXPECT(Mac(0x24, "Enter") == Web("Enter") && Mac(0x31, "SpaceBar") == Web("Space") && Mac(0x7B, "Left") == Web("ArrowLeft"));
	EXPECT(Mac(0x37, "LeftControl") == Web("MetaLeft") && Mac(0x3B, "LeftCommand") == Web("ControlLeft"));
	EXPECT(Named("Q") == Web("KeyQ") && Named("Zero") == Web("Digit0") && Named("BackSpace") == Web("Backspace") && Named("F12") == Web("F12"));
	EXPECT(Named("Apostrophe") == Web("Quote") && Named("Quote") == 0 && Named("Gamepad_FaceButton_Bottom") == 0 && Named("") == 0);
	for (const char* Name : { "SpaceBar", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Tab", "Enter", "Escape", "Insert",
		"Delete", "Home", "End", "PageUp", "PageDown", "Up", "Down", "Right", "CapsLock", "NumLock", "ScrollLock", "Pause", "Semicolon", "Equals",
		"Comma", "Hyphen", "Period", "Slash", "Tilde", "LeftBracket", "RightBracket", "Backslash", "NumPadOne", "NumPadTwo", "NumPadThree",
		"NumPadFour", "NumPadFive", "NumPadSix", "NumPadSeven", "NumPadEight", "NumPadNine", "Multiply", "Add", "Subtract", "Decimal",
		"LeftShift", "RightShift", "RightControl", "LeftAlt", "RightAlt", "RightCommand" })
	{
		Expect(Named(Name) != 0, Name, __LINE__);
	}
}

static const char Menu[] = R"(<!doctype html>
<style>:root{--accent:#f00} b{position:absolute;left:0;top:0;width:50px;height:50px;background:var(--accent)} button{position:absolute;left:0;top:60px}</style>
<b data-value="health"></b><button data-call="use" data-with='["Sword"]'>Use</button>
<script>
lilyframe.values.level = 3;
lilyframe.provide({
	heal(amount) { return lilyframe.values.health += amount; },
	async cost(item) { return (await lilyframe.app.price(item)).gold; },
	fail() { throw new Error("no luck"); },
});
</script>)";

/** A function of the program's that always gives this. */
static FLilyFrameView::FFunction Answers(const std::string& Json)
{
	return [Json](const std::string&, const std::string&, const FLilyFrameReply& Reply) { WELL(Reply.Give(Json)); };
}

/** An HTML page bound to the program: values, calls both ways, a style, and what goes wrong. */
static void Bound(const FLilyFrameLibrary& Library, bool bThreaded)
{
	std::printf("an HTML page bound to the program, %s\n", bThreaded ? "on a thread of its own" : "on the game thread");
	FGame Game(Library, bThreaded, 300, 200);
	FLilyFrameView& View = *Game.View;
	const std::thread::id Own = std::this_thread::get_id();
	std::vector<std::string> Used;
	WELL(View.OpenSources({ { "menu.html", Menu } }));
	WELL(View.Set("health", "10"));
	WELL(View.Define("use", [&](const std::string& Name, const std::string& Arguments, const FLilyFrameReply& Reply) {
		EXPECT(std::this_thread::get_id() == Own && Name == "use");
		Used.push_back(Arguments);
		// The page may stand here, waiting for it: what it is given now does not wait for the page.
		WELL(View.Define("another", Answers("1")));
		WELL(View.Set("used", Arguments));
		WELL(Reply.Give("null"));
	}));

	EXPECT(Game.Call("heal", "[5]") == "15");
	EXPECT(Game.Until(LFE_EVENT_VALUE, "health") == "health=15");
	std::string Json;
	WELL(View.Get("health", Json));
	EXPECT(Json == "15");
	WELL(View.Get("level", Json));
	EXPECT(Json == "3");
	EXPECT(View.Get("levl", Json).Status == LFE_OK && Json.empty());
	EXPECT(View.Set("health", "{").Status == LFE_INVALID_ARGUMENT);

	// The program's functions: one that answers, later and elsewhere, that fails, that says nonsense, that nobody has.
	EXPECT(FLilyFrameView::Split("a=b=c") == std::pair<std::string, std::string>("a", "b=c"));
	WELL(View.Define("price", [&](const std::string&, const std::string& Arguments, const FLilyFrameReply& Reply) {
		EXPECT(std::this_thread::get_id() == Own && Arguments == "[\"Sword\"]" && Reply.GetNumber() > 0);
		WELL(Reply.Give("{\"gold\": 5}"));
		EXPECT(Reply.Give("{\"gold\": 6}").Status == LFE_INVALID_ARGUMENT);
	}));
	EXPECT(Game.Call("cost", "[\"Sword\"]") == "5");
	std::thread Later;
	WELL(View.Define("price", [&](const std::string&, const std::string&, const FLilyFrameReply& Reply) {
		Later = std::thread([Reply] {
			std::this_thread::sleep_for(20ms);
			WELL(Reply.Give("{\"gold\": 7}"));
		});
	}));
	EXPECT(Game.Call("cost", "[\"Sword\"]") == "7");
	Later.join();
	WELL(View.Define("price", [](const std::string&, const std::string&, const FLilyFrameReply& Reply) { Reply.Fail("the shop is closed"); }));
	EXPECT(Game.Call("cost", "[\"Sword\"]").find("the shop is closed") != std::string::npos);
	WELL(View.Define("price", [](const std::string&, const std::string&, const FLilyFrameReply&) { throw std::runtime_error("no such item"); }));
	EXPECT(Game.Call("cost", "[\"Sword\"]").find("no such item") != std::string::npos);
	WELL(View.Define("price", [](const std::string&, const std::string&, const FLilyFrameReply& Reply) {
		EXPECT(Reply.Give("gold").Status == LFE_INVALID_ARGUMENT);
	}));
	EXPECT(Game.Call("cost", "[\"Sword\"]").find("error: ") == 0);
	WELL(View.Define("price", nullptr));
	EXPECT(Game.Call("cost", "[\"Sword\"]").find("no function price") != std::string::npos);
	View.Otherwise = [&](const std::string& Name, const std::string&, const FLilyFrameReply& Reply) {
		EXPECT(Name == "price");
		WELL(View.Answer(uint32_t(Reply.GetNumber()), "{\"gold\": 8}"));
	};
	EXPECT(Game.Call("cost", "[\"Sword\"]") == "8");

	EXPECT(Game.Call("fail").find("no luck") != std::string::npos);
	EXPECT(Game.Call("fial").find("error: ") == 0);
	FLilyFrameError Error;
	EXPECT(View.Call("heal", "[1]", nullptr, Error) == 0 && !Error);
	EXPECT(Game.Until(LFE_EVENT_VALUE, "health") == "health=16");

	Game.Click(10, 70);
	EXPECT(Game.Until([&] { return !Used.empty(); }) && Used.front() == "[\"Sword\"]");
	WELL(View.Get("used", Json));
	EXPECT(Json == "[\"Sword\"]");

	Game.UntilColour(40, 40, 0xFF0000, __LINE__);
	WELL(View.Style("--accent", "#0000ff"));
	Game.UntilColour(40, 40, 0x0000FF, __LINE__);
	WELL(View.Style("--accent", ""));
	Game.UntilColour(40, 40, 0xFF0000, __LINE__);
	EXPECT(!View.Describe(Json) && Json.empty());

	// The page is let go while it waits for the program, which does not come: its call ends with an error, and so does it.
	Game.Click(10, 70);
	std::this_thread::sleep_for(bThreaded ? 200ms : 0ms);
	WELL(View.Destroy());
	EXPECT(Library.Finish(5s) && Used.size() == 1);
	EXPECT(View.Set("health", "1").Status == LFE_INVALID_VIEW && View.Define("new", [](auto&&...) {}).Status == LFE_INVALID_VIEW);
}

/** A page waits for the program: no other page keeps the program from serving it. */
static void Two(const FLilyFrameLibrary& Library)
{
	std::printf("two pages, one of which waits\n");
	FGame First(Library, true, 300, 200), Second(Library, true, 300, 200);
	int Used = 0;
	WELL(First.View->OpenSources({ { "menu.html", Menu } }));
	WELL(First.View->Define("use", [&](const std::string&, const std::string&, const FLilyFrameReply&) { ++Used; }));
	EXPECT(First.Until(LFE_EVENT_LOADED) != "nothing");
	WELL(Second.View->OpenSources({ { "menu.html", Menu } }));
	EXPECT(Second.Until(LFE_EVENT_LOADED) != "nothing");
	First.Click(10, 70);
	std::this_thread::sleep_for(200ms);
	WELL(Second.View->Define("price", Answers("{\"gold\": 1}")));
	WELL(Second.View->Destroy());
	EXPECT(Used == 0 && First.Until([&] { return Used == 1; }));
	EXPECT(First.Call("heal", "[1]") != "nothing" && Library.Finish(5s));
}

/** The menu every adapter shows, used by a person: ../examples/menu.html. */
static void SharedMenu(const FLilyFrameLibrary& Library, const std::string& Pages, const std::string& Pictures)
{
	std::printf("the shared menu, in HTML\n");
	FGame Game(Library, true, 300, 260);
	FLilyFrameView& View = *Game.View;
	int Saved = 0;
	WELL(View.Open(Pages + "/menu.html"));
	WELL(View.Define("save", [&](const std::string&, const std::string&, const FLilyFrameReply&) { ++Saved; }));
	WELL(View.Set("name", "\"Zo\""));
	WELL(View.Set("volume", "10"));
	EXPECT(Game.Until(LFE_EVENT_LOADED) == "Settings");
	Game.Click(189, 118); // "-"
	EXPECT(Game.Until(LFE_EVENT_VALUE, "volume") == "volume=0");
	Game.Click(160, 74);
	WELL(View.Text("\xC3\xA9"));
	EXPECT(Game.Until(LFE_EVENT_VALUE, "name") == "name=\"Zo\xC3\xA9\"");
	Game.Click(249, 191); // "Save", one line lower: "The sound is off." is shown.
	EXPECT(Game.Until([&] { return Saved == 1; }));
	Game.Rest();
	Game.Save(Pictures + "/menu.bmp");
	EXPECT(Game.Call("change", "[30]") == "30");
}

static std::string Read(const std::string& File)
{
	std::ostringstream Text;
	Text << std::ifstream(File, std::ios::binary).rdbuf();
	return Text.str();
}

static void Write(const std::string& File, const std::string& Text)
{
	std::ofstream(File, std::ios::binary) << Text;
}

static std::string With(std::string Text, const std::string& Old, const std::string& New)
{
	const size_t At = Text.find(Old);
	EXPECT(At != std::string::npos);
	return At == std::string::npos ? Text : Text.replace(At, Old.size(), New);
}

static constexpr char Items[] = R"([{"name":"Sword","count":1,"rank":"epic"},{"name":"Potion","count":5,"rank":"common"}])";

/** A page in Froglet and MOSS, on a thread of its own: it waits for the prices of the program, and the program never for it. */
static void Hud(const FLilyFrameLibrary& Library, const std::string& Pages, const std::string& Pictures)
{
	std::printf("a page in Froglet\n");
	FGame Game(Library, true, 300, 260, LFE_VIEW_WATCH);
	FLilyFrameView& View = *Game.View;
	std::vector<std::string> Used;
	int Asked = 0;
	WELL(View.Open(Pages + "/hud.fletx"));
	WELL(View.Define("price", [&](const std::string&, const std::string& Arguments, const FLilyFrameReply& Reply) {
		EXPECT(Reply.GetNumber() == -1);
		++Asked;
		if (Arguments != "[\"Shield\"]")
		{
			WELL(Reply.Give(Arguments == "[\"Sword\"]" ? "250" : "12"));
		}
	}));
	WELL(View.Define("use", [&](const std::string&, const std::string& Arguments, const FLilyFrameReply&) { Used.push_back(Arguments); }));
	WELL(View.Set("health", "25"));
	WELL(View.Set("items", Items));
	EXPECT(Game.Until(LFE_EVENT_LOADED) != "nothing");
	Game.UntilColour(20, 49, 0xF5A524, __LINE__);
	EXPECT(Game.Until([&] { return Asked >= 2; }));
	Game.Rest();
	Game.Save(Pictures + "/hud.bmp");
	WELL(View.Style("color.low", "#00ff00"));
	Game.UntilColour(20, 49, 0x00FF00, __LINE__);
	WELL(View.Style("color.low", ""));
	WELL(View.Style("color.accent", "#2f9e44"));

	EXPECT(Game.Call("heal", "[50]") == "75");
	EXPECT(Game.Until(LFE_EVENT_VALUE) == "health=75");
	Game.UntilColour(20, 49, 0x2F9E44, __LINE__);
	Game.Click(40, 80);
	EXPECT(Game.Until([&] { return !Used.empty(); }) && Used.front() == "[\"Sword\"]");
	std::string Json;
	WELL(View.Describe(Json));
	EXPECT(Json.find("List<Item>") != std::string::npos);

	const auto Names = [&](const std::string& Said, std::initializer_list<const char*> Words) {
		for (const char* const Word : Words)
		{
			Expect(Said.find(Word) != std::string::npos, (Said + ": it does not say " + Word).c_str(), __LINE__);
		}
	};
	Names(View.Set("helth", "1").Text, { "the page has no value helth", "health?" });
	Names(View.Set("health", "\"x\"").Text, { "health", "Int" });
	Names(View.Set("items", R"([{"name":"Potion"}])").Text, { "items[0]", "count" });
	Names(View.Style("color.lo", "red").Text, { "color.lo", "color.low" });
	Names(Game.Call("heal"), { "error: ", "heal(amount: Int)" });
	Names(Game.Call("hel", "[1]"), { "error: ", "heal?" });

	// A function that does not answer a page that waits: null is no price, an error in the page, which goes on.
	WELL(View.Set("items", R"([{"name":"Shield","count":1,"rank":"rare"}])"));
	EXPECT(Game.Until(LFE_EVENT_CONSOLE, "price") != "nothing");
	WELL(View.Set("items", Items));

	WELL(View.Set("health", "25"));
	Game.UntilColour(20, 49, 0xF5A524, __LINE__);
	const std::string Styles = Pages + "/hud.moss", Page = Pages + "/hud.fletx", Good = Read(Page);
	Write(Styles, With(Read(Styles), "#f5a524", "#0000ff"));
	Game.UntilColour(20, 49, 0x0000FF, __LINE__);
	WELL(View.Get("health", Json));
	EXPECT(Json == "25");
	Write(Page, With(Good, "{health()}", "{helth()}"));
	Names(Game.Until(LFE_EVENT_DIAGNOSTIC, "\"file\""), { "hud.fletx", "\"line\"", "helth" });
	EXPECT(Game.Call("heal", "[1]") == "26");
	Write(Page, Good);
	EXPECT(Game.Until(LFE_EVENT_LOADED) != "nothing");
	WELL(View.Set("health", "90"));
	Game.UntilColour(20, 49, 0x2F9E44, __LINE__);
}

/** A script, which this thread runs: it is called, and answers at once. */
static void Rules(const FLilyFrameLibrary& Library, const std::string& Pages)
{
	std::printf("a script in Froglet\n");
	const auto Open = [&](const std::string& File, FLilyFrameError& Error) {
		lfe_view_options Options = {};
		Options.width = Options.height = 1;
		std::unique_ptr<FLilyFrameView> View = FLilyFrameView::Create(Library, Options, nullptr, Error);
		WELL(Error);
		WELL(View->Open(File));
		Error = View->Wait(LFE_WAIT_LOADED, 60000);
		return View;
	};
	FLilyFrameError Error;
	std::string Json;
	const auto Script = Open(Pages + "/rules.flet", Error);
	WELL(Error);
	std::string Random = "1";
	WELL(Script->Define("random", [&](const std::string&, const std::string& Arguments, const FLilyFrameReply& Reply) {
		EXPECT(Arguments == "[10]");
		WELL(Reply.Give(Random));
	}));
	WELL(Script->CallNow("strike", "[10, 3]", 60000, Json));
	EXPECT(Json == "{\"damage\":7,\"critical\":false}");
	Random = "0";
	WELL(Script->Set("level", "2"));
	WELL(Script->CallNow("strike", "[10]", 60000, Json));
	EXPECT(Json == "{\"damage\":40,\"critical\":true}");
	WELL(Script->CallNow("levelUp", {}, 60000, Json));
	EXPECT(Json == "3");
	lfe_event Event;
	std::string Text;
	bool bSaid = false;
	while (Script->Poll(Event, Text))
	{
		bSaid = bSaid || (Event.kind == LFE_EVENT_CONSOLE && Text == "level 3");
	}
	EXPECT(bSaid);
	EXPECT(Script->CallNow("levelUpp", {}, 60000, Json).Text.find("levelUp") != std::string::npos);

	const std::string Broken = Pages + "/broken.flet";
	Write(Broken, "export fun half(of: Int): Int {\n    return off / 2;\n}\n");
	Open(Broken, Error);
	EXPECT(Error.Status == LFE_LOAD_FAILED && Error.Text.find("broken.flet:2:12") != std::string::npos);
}

/** A page belongs to the thread that updates it: elsewhere its end is refused, and possible once that thread is gone. */
static void Elsewhere(const FLilyFrameLibrary& Library)
{
	std::printf("a page of another thread\n");
	lfe_view_options Options = {};
	Options.width = Options.height = 100;
	Options.flags = LFE_VIEW_NO_SCRIPTS;
	FLilyFrameError Error;
	const auto View = FLilyFrameView::Create(Library, Options, nullptr, Error);
	WELL(Error);
	WELL(View->LoadHtml("<p>theirs"));
	std::atomic<bool> bUpdated = false, bRefused = false;
	std::function<void()> Work = [&]
	{
		double Next;
		WELL(View->Update(Next));
		bUpdated = true;
		bRefused.wait(false);
	};
	// (A page wants 1 MiB of its thread's stack, and a std::thread has half of it on a Mac.)
	pthread_attr_t Large;
	pthread_attr_init(&Large);
	pthread_attr_setstacksize(&Large, 4 << 20);
	pthread_t Other;
	pthread_create(&Other, &Large, [](void* Given) -> void* { (*static_cast<std::function<void()>*>(Given))(); return nullptr; }, &Work);
	while (!bUpdated)
	{
		std::this_thread::sleep_for(1ms);
	}
	EXPECT(View->Destroy().Status == LFE_WRONG_THREAD);
	WELL(View->Resize(50, 50, 1));
	bRefused = true;
	bRefused.notify_all();
	pthread_join(Other, nullptr);
	WELL(View->Destroy());
	EXPECT(View->Resize(60, 60, 1).Status == LFE_INVALID_VIEW);
}

/** A page of the web, from this program's own server, then one of the program's in the same view. */
static void Web(const FLilyFrameLibrary& Library, bool bThere, const std::string& Folder, const std::string& Pictures)
{
	const std::string Address = site_open();
	FGame Game(Library, true);
	FLilyFrameView& View = *Game.View;
	if (const FLilyFrameError Error = View.Open(Address))
	{
		EXPECT(!bThere);
		std::printf("a page of the web: not checked, %s\n", Error.Text.c_str());
		return;
	}
	std::printf("a page of the web\n");
	EXPECT(bThere);
	EXPECT(Game.Until(LFE_EVENT_ADDRESS) == "http" + Address.substr(4));
	EXPECT(Game.Until(LFE_EVENT_LOADED) == "Shop");
	EXPECT(Game.UntilPicture(480, 400));
	Game.UntilColour(150, 100, 0xC80000, __LINE__);
	Game.Save(Pictures + "/site.bmp");
	Game.Click(150, 100);
	Game.UntilColour(150, 100, 0x00C800, __LINE__);

	// Nothing of the program's reaches it.
	EXPECT(Game.Until([] { return site_was_asked("/clicked") != 0; }) && !site_was_asked("/given"));
	WELL(View.SetInt("secret", 1));
	EXPECT(Game.Until(LFE_EVENT_CONSOLE, "nothing of the application's") != "nothing");
	EXPECT(Game.Call("heal", "[1]").find("error: a page of the web") == 0);

	WELL(View.Open(Folder + "/index.html"));
	EXPECT(Game.Until(LFE_EVENT_LOADED, "LilyFrame anywhere") != "nothing");
	Game.UntilColour(58, 132, 0x2F6FDE, __LINE__);
	WELL(View.Open("http://127.0.0.1:1/"));
	EXPECT(Game.Until(LFE_EVENT_LOAD_FAILED, "127.0.0.1:1") != "nothing");
}

/** A site that is given something of the program's, and another: two servers of this program's own. */
static void BoundSite(const FLilyFrameLibrary& Library, bool bThreaded)
{
	std::printf("a site bound to the program, %s\n", bThreaded ? "on a thread of its own" : "on the game thread");
	const std::string First = "http" + std::string(site_open()).substr(4), Second = "http" + std::string(site_open()).substr(4);
	const std::string Site = First.substr(0, First.find("/shop")), Other = Second.substr(0, Second.find("/shop"));
	FGame Game(Library, bThreaded, 300, 200);
	FLilyFrameView& View = *Game.View;
	int Bought = 0;
	WELL(View.Define("buy", [&](const std::string&, const std::string& Arguments, const FLilyFrameReply& Reply) {
		if (Arguments != "[\"Potion\"]")
		{
			WELL(Reply.Fail("nothing in /secret/stock"));
			return;
		}
		++Bought;
		WELL(Reply.Give("\"Sold\""));
	}));
	WELL(View.Define("sell", [&](const std::string&, const std::string&, const FLilyFrameReply&) { Bought = -1; }));
	View.Otherwise = [&](const std::string& Name, const std::string&, const FLilyFrameReply& Reply) {
		EXPECT(Name == "absent");
		WELL(Reply.Give("3"));
	};

	// An own page before it, and one after it, call the same function.
	const std::string Own = "<title>Own</title><script>lilyframe.app.buy('Potion').then(lilyframe.postMessage)</script>";
	WELL(View.OpenSources({ { "own.html", Own } }));
	EXPECT(Game.Until(LFE_EVENT_MESSAGE) == "\"Sold\"" && Bought == 1);
	WELL(View.Allow(Site, "buy absent", "gold"));
	EXPECT(View.Allow("docs.example.com", "", "").Status == LFE_INVALID_ARGUMENT);
	WELL(View.Open(First));
	WELL(View.SetInt("gold", 100));
	EXPECT(Game.Until(LFE_EVENT_ADDRESS) == First && Game.Ways == 0);
	EXPECT(Game.Until(LFE_EVENT_LOADED) == "Shop");
	bool bWent = true;
	WELL(View.Go(LFE_GO_BACK, bWent));
	EXPECT(!bWent);

	// Functions both ways, a value, a message.
	EXPECT(Game.Run("lilyframe.app.buy('Potion')", Site) == "\"Sold\"" && Bought == 2);
	EXPECT(Game.Run("lilyframe.app.buy('Sword').catch((e) => e.message)") == "\"buy failed\"");
	EXPECT(Game.Until(LFE_EVENT_CONSOLE, "/secret/stock") != "nothing");
	EXPECT(Game.Run("lilyframe.app.sell().catch(() => 'refused')") == "\"refused\"" && Bought == 2);
	EXPECT(Game.Run("lilyframe.app.absent()") == "3");
	EXPECT(Game.Run("lilyframe.values.gold") == "100" && Game.Run("lilyframe.values.gold = 88") == "88");
	EXPECT(Game.Until(LFE_EVENT_VALUE) == "gold=88");
	Game.Run("lilyframe.onmessage = (m) => lilyframe.postMessage([m]); lilyframe.provide({discount: (n) => n + 1}); 0");
	WELL(View.Post("1"));
	EXPECT(Game.Until(LFE_EVENT_MESSAGE) == "[1]");
	EXPECT(Game.Call("discount", "[25]") == "26");
	FLilyFrameError Error;
	EXPECT(View.RunScript("1", Other, nullptr, Error) == 0 && Error.Status == LFE_NOTHING && !Error.Text.empty());

	// The user goes to the other site, which has functions too. Until the program takes its address, nothing it says goes there.
	WELL(View.Allow(Other, "buy", ""));
	Game.Run("document.body.innerHTML = `<a href='" + Second + "' style='position:absolute;inset:0'>there</a>`; 0");
	Game.Click(50, 50);
	for (const auto End = std::chrono::steady_clock::now() + Patience; Error && std::chrono::steady_clock::now() < End;)
	{
		View.Wait(LFE_WAIT_IDLE, 50);
		View.RunScript("1", Other, nullptr, Error);
	}
	std::string Json;
	EXPECT(!Error && View.CallNow("discount", "[1]", 10000, Json).Text.find("has not taken the event that says by which one") != std::string::npos);
	EXPECT(Game.Until(LFE_EVENT_ADDRESS) == Second && Game.Ways == 1);
	EXPECT(Game.Run("typeof lilyframe.app.buy", Other) == "\"function\"");
	WELL(View.Disallow(Other));
	WELL(View.Go(LFE_GO_RELOAD, bWent));
	EXPECT(bWent && Game.Until([&] { return Game.Run("typeof lilyframe") == "\"undefined\""; }));

	// Back. A call that waits for the program as all is taken back is not made any more, nor is one after it.
	WELL(View.Go(LFE_GO_BACK, bWent));
	EXPECT(bWent && Game.Until(LFE_EVENT_ADDRESS, First) == First && Game.Ways == 2);
	EXPECT(Game.Run("lilyframe.app.buy('Potion')") == "\"Sold\"" && Bought == 3);
	const auto Wrote = [&](const char* Gold) {
		std::string Now;
		for (const auto End = std::chrono::steady_clock::now() + Patience; Now != Gold && std::chrono::steady_clock::now() < End; View.Get("gold", Now))
		{
			View.Wait(LFE_WAIT_IDLE, 50);
		}
		return Now == Gold;
	};
	View.RunScript("lilyframe.app.buy('Potion'); lilyframe.values.gold = 5", Site, nullptr, Error);
	WELL(Error);
	EXPECT(Wrote("5"));
	WELL(View.Disallow(Site));
	EXPECT(Game.Run("lilyframe.app.buy('Potion').catch(() => 'refused')") == "\"refused\"" && Bought == 3);

	// A page of the program's that does not come: the site there goes on. Then one that does.
	WELL(View.Allow(Site, "buy", "gold"));
	WELL(View.LoadFolder("/no/such/folder", "index.html"));
	EXPECT(Game.Until(LFE_EVENT_LOAD_FAILED) != "nothing");
	EXPECT(Game.Run("lilyframe.app.buy('Potion')", Site) == "\"Sold\"" && Bought == 4);
	WELL(View.OpenSources({ { "own.html", Own } }));
	EXPECT(Game.Until(LFE_EVENT_ADDRESS).empty() && Game.Ways == 0);
	EXPECT(Game.Until(LFE_EVENT_MESSAGE) == "\"Sold\"" && Bought == 5);

	// What is taken back is so for the call a site makes as it starts too, before its address was taken. (On the game thread it was made at once.)
	const char* const Page = std::exchange(site_page, "<script>lilyframe.app.buy('Potion'); lilyframe.values.gold = 7</script>");
	WELL(View.Open(First));
	EXPECT(Wrote("7"));
	WELL(View.Disallow(Site));
	EXPECT(Game.Run("typeof lilyframe") == "\"undefined\"" || Game.Run("lilyframe.app.buy('Potion').catch(() => 0)") == "0");
	EXPECT(Bought == (bThreaded ? 5 : 6));

	// The same where it keeps something else: it is told that this is refused. What another site is given changes nothing for it.
	site_page = "<script>lilyframe.app.buy('Potion').catch(() => 'refused').then(lilyframe.postMessage); lilyframe.values.gold = 8</script>";
	for (const bool bOther : { false, true })
	{
		Bought = 0;
		WELL(View.OpenSources({ { "own.html", "" } }));
		WELL(View.Allow(Site, "buy", "gold"));
		WELL(View.Open(First));
		EXPECT(Wrote("8"));
		WELL(View.Allow(bOther ? Other : Site, "sell", "gold"));
		WELL(View.Disallow(Other));
		const bool bBuys = bOther || !bThreaded;
		EXPECT(Game.Until(LFE_EVENT_MESSAGE) == (bBuys ? "\"Sold\"" : "\"refused\"") && Bought == bBuys);
	}
	site_page = Page;
}

int main(int Count, char** Arguments)
{
	if (Count != 6)
	{
		return 2;
	}
	const std::string Pages = Arguments[3], Frog = Arguments[4], Pictures = Arguments[5];
	void* const File = dlopen(Arguments[1], RTLD_NOW | RTLD_LOCAL);
	if (!File)
	{
		std::printf("%s\n", dlerror());
		return 1;
	}
	static FLilyFrameLibrary Library;
	EXPECT(Library.Bind([](const char*) -> void* { return nullptr; }) == "it has no function lfe_abi_version");
	EXPECT(Library.Bind([](const char*) { return reinterpret_cast<void*>(+[]() -> uint32_t { return 2; }); }).find("version 2") != std::string::npos);
	const std::string Why = Library.Bind([File](const char* Name) { return dlsym(File, Name); });
	if (!Why.empty())
	{
		std::printf("%s: %s\n", Arguments[1], Why.c_str());
		return 1;
	}
	lfe_library_options Options = {};
	Options.size = sizeof(Options);
	Options.frog = Frog.c_str();
	EXPECT(Library.init(LFE_ABI_VERSION, &Options) == LFE_OK);
	lfe_view_options Wrong = {};
	FLilyFrameError Error;
	EXPECT(!FLilyFrameView::Create(Library, Wrong, nullptr, Error) && Error.Status == LFE_INVALID_ARGUMENT && !Error.Text.empty());

	Page(Library, Arguments[2], true);
	Page(Library, Arguments[2], false);
	Keys(Library);
	Elsewhere(Library);
	Bound(Library, true);
	Bound(Library, false);
	Two(Library);
	SharedMenu(Library, Pages, Pictures);
	lfe_machine Machine = {};
	Machine.size = sizeof(Machine);
	EXPECT(reinterpret_cast<decltype(&lfe_machine_info)>(dlsym(File, "lfe_machine_info"))(&Machine) == LFE_OK);
	Web(Library, Machine.web != 0, Arguments[2], Pictures);
	if (Machine.web)
	{
		BoundSite(Library, true);
		BoundSite(Library, false);
	}
	if (Frog.empty())
	{
		std::printf("the page and the script in Froglet: not checked, there is no frog here ($LILYFRAME_FROG, or on the PATH)\n");
	}
	else
	{
		Hud(Library, Pages, Pictures);
		Rules(Library, Pages);
	}
	EXPECT(Library.Finish(5s));
	std::printf("%d checks, %d failed\n", Checks.load(), Failures.load());
	return Failures != 0;
}
