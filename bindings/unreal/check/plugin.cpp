// The plugin and its examples as Unreal would drive them, on the stand-ins for its headers (stand-ins/CoreMinimal.h says what they are
// worth), with the real library and pages, without a window. Built and run by check.sh:
// plugin <a project, its pages in Content> <the plugin's folder, with its library> <frog, or ""> <pictures>

#include "Engine/GameViewportClient.h"
#include "Engine/Texture2D.h"
#include "Engine/World.h"
#include "Framework/Application/SlateApplication.h"
#include "GameFramework/PlayerController.h"
#include "HAL/PlatformApplicationMisc.h"
#include "HAL/PlatformProcess.h"
#include "HudExample.h"
#include "Interfaces/IPluginManager.h"
#include "LilyFrameInternal.h"
#include "LilyFrameLibrary.h"
#include "LilyFrameWidget.h"
#include "MenuExample.h"
#include "Misc/App.h"
#include "Misc/Paths.h"
#include "Modules/ModuleManager.h"
#include "PageExample.h"
#include "RulesExample.h"
#include "SLilyFrameView.h"

#include <fstream>
#include <sstream>

#include "../../c/check_site.h"

using namespace std::chrono_literals;
using LilyFrame::FromUtf8;
using LilyFrame::ToUtf8;
using FArguments = TArray<TSharedPtr<FJsonValue>>;

#if PLATFORM_MAC
#define LIBRARY(Name) "lib" Name ".dylib"
#else
#define LIBRARY(Name) "lib" Name ".so"
#endif

/** (A busy machine is slow, not wrong.) */
static constexpr auto Patience = 60s;

static int32 Checks;
static int32 Failures;

static void Expect(bool bGood, const char* What, int32 Line)
{
	++Checks;
	if (!bGood)
	{
		++Failures;
		std::printf("  line %d: %s\n", Line, What);
	}
}
#define EXPECT(...) Expect(static_cast<bool>(__VA_ARGS__), #__VA_ARGS__, __LINE__)

/** Whether a line that holds this was logged. */
static bool Logged(const std::string& Part)
{
	const auto Holds = [&](const std::string& Line) { return Line.find(Part) != std::string::npos; };
	return std::any_of(Stub::Logged.begin(), Stub::Logged.end(), Holds);
}

/** The system's input methods: they compose in the one context that is active. */
class FInputMethods final : public ITextInputMethodSystem
{
public:
	struct FNotifier final : ITextInputMethodChangeNotifier
	{
		explicit FNotifier(const TSharedRef<ITextInputMethodContext>& InContext) : Context(InContext) {}
		virtual void NotifyLayoutChanged(const ELayoutChangeType) override { ++Moves; }
		virtual void CancelComposition() override
		{
			++Cancels;
			Context.Pin()->EndComposition();
		}

		const TWeakPtr<ITextInputMethodContext> Context;
		int32 Moves = 0;
		int32 Cancels = 0;
	};

	virtual TSharedPtr<ITextInputMethodChangeNotifier> RegisterContext(const TSharedRef<ITextInputMethodContext>& Context) override
	{
		++Contexts;
		const TSharedRef<FNotifier> Made = MakeShared<FNotifier>(Context);
		Notifier = Made;
		return Made;
	}
	virtual void UnregisterContext(const TSharedRef<ITextInputMethodContext>& Context) override
	{
		EXPECT(!IsActiveContext(Context));
		--Contexts;
	}
	virtual void ActivateContext(const TSharedRef<ITextInputMethodContext>& Context) override { Active = Context; }
	virtual void DeactivateContext(const TSharedRef<ITextInputMethodContext>& Context) override
	{
		EXPECT(IsActiveContext(Context));
		Active.Reset();
	}
	virtual bool IsActiveContext(const TSharedRef<ITextInputMethodContext>& Context) const override { return Active.Get() == &Context.Get(); }

	TSharedPtr<ITextInputMethodContext> Active;
	/** The last context's. */
	TSharedPtr<FNotifier> Notifier;
	int32 Contexts = 0;
};
static FInputMethods InputMethods;

/** A game with a page on its screen: the engine's frames, what is painted, and the mouse and the keys as Slate tells them. */
class FGame
{
public:
	explicit FGame(float Width = 480.0f, float Height = 400.0f, float Scale = 1.0f)
	{
		Geometry.StubSize = FVector2f(Width, Height);
		Geometry.StubPlace = FVector2f(1000.0f, 500.0f);
		Geometry.Scale = Scale;
	}
	FGame(const FGame&) = delete;
	~FGame()
	{
		Widget.Reset();
		Drawn.StubBoxes.clear();
		Stub::Collect();
	}

	/** Shows a page, and writes down what it says. */
	void Show(const TSharedRef<FLilyFramePage>& Page)
	{
		Hear(Page->OnMessage, "message");
		Hear(Page->OnLoaded, "loaded");
		Hear(Page->OnTitleChanged, "title");
		Hear(Page->OnOpenRequested, "open");
		Hear(Page->OnAddress, "address");
		Hear(Page->OnLoadFailed, "failed");
		Widget = SNew(SLilyFrameView).Page(Page).DesiredSize(FVector2D(300, 200));
	}

	/** Writes down what a page in UMG says, by its events for Blueprints. Take shows it. */
	void Hear(ULilyFrameWidget& Umg)
	{
		Hear(Umg.OnMessage.StubAll, "message");
		Hear(Umg.OnLoaded.StubAll, "loaded");
		Hear(Umg.OnAddress.StubAll, "address");
		Hear(Umg.OnLoadFailed.StubAll, "failed");
		Umg.OnValueChanged.StubAll.AddLambda([this](const FString& Name, const FString& Json) { Said.push_back({ "value", ToUtf8(Name) + "=" + ToUtf8(Json) }); });
		Umg.OnReturn.StubAll.AddLambda([this](int32 Call, const FString& Json, const FString& Error) {
			Returned.push_back({ Call, Error.IsEmpty() ? ToUtf8(Json) : "error: " + ToUtf8(Error) });
		});
	}
	void Take(UWidget& Umg) { Widget = StaticCastSharedRef<SLilyFrameView>(Umg.TakeWidget()); }

	/** One frame. The widget is painted when it asked for it. */
	void Frame()
	{
		FTSTicker::GetCoreTicker().Tick(0.016f);
		if (Widget)
		{
			std::erase_if(Widget->StubTimers, [](const auto& Timer) { return Timer->StubDelegate.Execute(0.0, 0.016f) == EActiveTimerReturnType::Stop; });
			if (Painted != Widget->StubInvalidated)
			{
				Paint();
			}
		}
		std::this_thread::sleep_for(4ms);
	}
	void Frames(int32 Count)
	{
		for (int32 Index = 0; Index < Count; ++Index)
		{
			Frame();
		}
	}

	void Paint(bool bEnabled = true)
	{
		Painted = Widget->StubInvalidated;
		Widget->StubGeometry = Geometry;
		Drawn.StubBoxes.clear();
		check(Widget->OnPaint(FPaintArgs(), Geometry, FSlateRect(), Drawn, 7, Style, bEnabled) == 7);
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
			Frame();
		}
		return true;
	}

	/** Runs until the page says something of this kind that holds Part, and passes over what it said before. What it said, or "nothing". */
	std::string Until(const std::string& Kind, const std::string& Part = {})
	{
		std::string Found = "nothing";
		Until([&] {
			while (!Said.empty())
			{
				const auto [Told, Text] = Said.front();
				Said.pop_front();
				if (Told == Kind && Text.find(Part) != std::string::npos)
				{
					Found = Text;
					return true;
				}
			}
			return false;
		});
		return Found;
	}

	/** Runs until On Return tells the answer to this call. */
	std::string Answer(int32 Call)
	{
		std::string Found = "nothing";
		Until([&] {
			const auto It = std::find_if(Returned.begin(), Returned.end(), [&](const auto& One) { return One.first == Call; });
			Found = It == Returned.end() ? Found : It->second;
			return It != Returned.end();
		});
		return Found;
	}

	/** Runs until nothing ran and nothing was painted for a hundred frames. False when that never comes. */
	bool Rest()
	{
		int32 Quiet = 0, Fired = 0, Paints = 0;
		return Until([&] {
			const int32 NowFired = FTSTicker::GetCoreTicker().StubFired;
			Quiet = Fired == NowFired && Paints == Painted ? Quiet + 1 : 0;
			Fired = NowFired;
			Paints = Painted;
			return Quiet == 100;
		});
	}

	/** The texture painted last; null when there is none. */
	UTexture2D* Texture() const { return Drawn.StubBoxes.empty() ? nullptr : static_cast<UTexture2D*>(Drawn.StubBoxes[0].Brush->GetResourceObject()); }

	/** One of its pixels, 0xAARRGGBB, once the render thread has done its work; 0 outside. */
	uint32 Pixel(int32 X, int32 Y) const
	{
		Stub::RenderThread.Flush();
		uint32 Colour = 0;
		if (Texture() && X < Texture()->GetSizeX() && Y < Texture()->GetSizeY())
		{
			std::memcpy(&Colour, &Texture()->GetResource()->StubPixels[size_t(Y * Texture()->GetSizeX() + X) * 4], 4);
		}
		return Colour;
	}

	/** Runs until that pixel has this colour, 0xRRGGBB. */
	bool UntilColour(int32 X, int32 Y, uint32 Colour)
	{
		const bool bSeen = Until([&] { return Pixel(X, Y) == (0xFF000000 | Colour); });
		if (!bSeen)
		{
			std::printf("  the colour is %08x, not ff%06x\n", Pixel(X, Y), Colour);
		}
		return bSeen;
	}

	/** Keeps the picture in a .bmp file, over the grey of a game. */
	void Save(const char* Name) const
	{
		Stub::RenderThread.Flush();
		std::vector<uint8> Pixels = Texture()->GetResource()->StubPixels;
		for (size_t At = 0; At < Pixels.size(); At += 4)
		{
			for (size_t Channel = 0; Channel < 4; ++Channel)
			{
				Pixels[At + Channel] = static_cast<uint8>(Pixels[At + Channel] + (Channel == 3 ? 0xFF : 0x58) * (0xFF - Pixels[At + 3]) / 0xFF);
			}
		}
		const uint32 Size = static_cast<uint32>(Pixels.size()), Width = Texture()->GetSizeX(), Height = Texture()->GetSizeY();
		// (A negative height says that the top row is the first.)
		const uint32 Numbers[] = { 54 + Size, 0, 54, 40, Width, 0u - Height, 1 | 32u << 16, 0, Size, 0, 0, 0, 0 };
		std::ofstream File(Pictures + "/" + Name, std::ios::binary);
		File.write("BM", 2).write(reinterpret_cast<const char*>(Numbers), sizeof(Numbers)).write(reinterpret_cast<const char*>(Pixels.data()), Size);
		EXPECT(File.good());
	}

	/** What Slate tells of a pointer at a place in the widget. */
	FPointerEvent At(float X, float Y, const FKey& Button = FKey()) const
	{
		FPointerEvent Event;
		Event.StubPlace = Geometry.LocalToAbsolute(FVector2f(X, Y));
		Event.StubButton = Button;
		return Event;
	}
	bool Move(float X, float Y) { return Widget->OnMouseMove(Geometry, At(X, Y)).IsEventHandled(); }
	bool Press(float X, float Y, const FKey& Button = EKeys::LeftMouseButton)
	{
		const FReply Reply = Widget->OnMouseButtonDown(Geometry, At(X, Y, Button));
		if (Reply.IsEventHandled())
		{
			EXPECT(Reply.StubCaptor.Get() == Widget.Get() && Reply.StubFocused.Get() == Widget.Get());
			Widget->OnFocusReceived(Geometry, FFocusEvent());
		}
		return Reply.IsEventHandled();
	}
	bool Release(float X, float Y, const FKey& Button = EKeys::LeftMouseButton)
	{
		const FReply Reply = Widget->OnMouseButtonUp(Geometry, At(X, Y, Button));
		if (Reply.bStubReleased)
		{
			Widget->OnMouseCaptureLost(FCaptureLostEvent());
		}
		return Reply.IsEventHandled();
	}
	void Click(float X, float Y)
	{
		EXPECT(Move(X, Y) && Press(X, Y) && Release(X, Y));
	}
	FCursorReply Cursor(float X, float Y) const { return Widget->OnCursorQuery(Geometry, At(X, Y)); }

	/** A key as Slate tells it: its name, a Mac's code for its place, what it types, and what is held with it. Whether the page takes it. */
	bool Type(const TCHAR* Name, uint32 Code, const TCHAR* Text, const FInputEvent& Held = {})
	{
		FKeyEvent Key;
		static_cast<FInputEvent&>(Key) = Held;
		Key.StubKey = FKey(Name);
		Key.StubCharacter = FString(Name).Len() == 1 ? Name[0] : 0;
		Key.StubCode = Code;
		const bool bTaken = Widget->OnKeyDown(Geometry, Key).IsEventHandled();
		for (; bTaken && *Text; ++Text)
		{
			FCharacterEvent Character;
			Character.StubCharacter = *Text;
			EXPECT(Widget->OnKeyChar(Geometry, Character).IsEventHandled());
		}
		Widget->OnKeyUp(Geometry, Key);
		return bTaken;
	}

	/** Where the pictures are kept. */
	static inline std::string Pictures;

	TSharedPtr<SLilyFrameView> Widget;
	FGeometry Geometry;
	FWidgetStyle Style;
	FSlateWindowElementList Drawn;
	/** What the page said and nobody asked for yet: its kind and its text. */
	std::deque<std::pair<std::string, std::string>> Said;

private:
	void Hear(FOnLilyFrameText& From, const char* Kind)
	{
		From.AddLambda([this, Kind](const FString& Text) { Said.push_back({ Kind, ToUtf8(Text) }); });
	}

	std::vector<std::pair<int32, std::string>> Returned;
	int32 Painted = -1;
};

static const char* Where(bool bThreaded)
{
	return bThreaded ? "on a thread of its own" : "on the game thread";
}

static TSharedPtr<FLilyFramePage> Make(bool bThreaded, bool bTransparent = false)
{
	return FLilyFramePage::Make({ .bTransparent = bTransparent, .bThreaded = bThreaded });
}

/** Without a library a page says what was tried, in what order, and does nothing. */
static void Missing(const FString& Plugin)
{
	std::printf("no library\n");
	unsetenv("LILYFRAME_EMBED");
	FString Why;
	EXPECT(!LilyFrame::GetLibrary(Why) && !Why.IsEmpty());

	LilyFrame::SetLibraryFile(TEXT("/no/given"));
	setenv("LILYFRAME_EMBED", "/no/named", 1);
	Stub::Plugin = TEXT("/no/Plugins/LilyFrame");
	{
		FGame Game;
		const TSharedPtr<FLilyFramePage> Page = Make(true);
		Game.Show(Page.ToSharedRef());
		EXPECT(!Page->OpenFolder(TEXT("Page")) && !Page->Post(TEXT("1")));
		const std::string Told = Game.Until("failed");
		const size_t Given = Told.find("/no/given:"), Named = Told.find("/no/named:");
		const size_t Packed = Told.find("/no/Plugins/LilyFrame/Binaries/ThirdParty/LilyFrame/");
		EXPECT(Given < Named && Named < Packed && Packed < Told.find("/no/Plugins/lib/" LIBRARY("lilyframe_embed") ":"));
		Game.Paint();
		EXPECT(Game.Drawn.StubBoxes.empty() && !Game.Move(1, 1) && !Game.Press(1, 1) && !Game.Type(TEXT("A"), 0, TEXT("a")));
	}
	unsetenv("LILYFRAME_EMBED");

	// A library that is another is passed over.
	Stub::Plugin = Plugin;
	const FString Folder = FPaths::Combine(Plugin, TEXT("Binaries/ThirdParty/LilyFrame"), FPlatformProcess::GetBinariesSubdirectory());
	LilyFrame::SetLibraryFile(FPaths::Combine(Folder, TEXT(LIBRARY("lilyframe_jsbridge"))));
	EXPECT(LilyFrame::GetLibrary(Why) && Why.IsEmpty());
}

/** The page every adapter shows, in the Slate widget, used by a person. */
static void InSlate(bool bThreaded)
{
	std::printf("a page in Slate, %s\n", Where(bThreaded));
	FGame Game;
	TSharedPtr<FLilyFramePage> Page = Make(bThreaded);
	Game.Show(Page.ToSharedRef());
	EXPECT(!Game.Widget->bStubTicks && Game.Widget->SupportsKeyboardFocus() && Game.Widget->ComputeDesiredSize(1.0f).X == 300 && InputMethods.Contexts == 1);
	EXPECT(Page->OpenFolder(TEXT("Page")) && Page->Post(TEXT("{\"host\": \"a check\"}")) && !Page->Post(TEXT("{")));
	Game.Paint();
	EXPECT(Game.Drawn.StubBoxes.empty());
	EXPECT(Game.Until("loaded") == "LilyFrame anywhere" && Game.Until("message") == "{\"kind\":\"ready\"}");
	// (A page that is quicker than the first frame has a picture of its first size, 640 x 480.)
	EXPECT(Game.Until([&] { return Game.Texture() && Game.Texture()->GetSizeX() == 480 && Game.Texture()->GetSizeY() == 400; }));
	EXPECT(Game.UntilColour(58, 132, 0x2f6fde));
	EXPECT(Game.Texture()->SRGB && Game.Texture()->NeverStream && Game.Texture()->LODGroup == TEXTUREGROUP_UI);
	const Stub::FBox Box = Game.Drawn.StubBoxes[0];
	EXPECT(Game.Drawn.StubBoxes.size() == 1 && Box.Layer == 7 && Box.Size.X == 480 && Box.Size.Y == 400 && Box.Effects == ESlateDrawEffect::PreMultipliedAlpha);
	Game.Paint(false);
	EXPECT(Game.Drawn.StubBoxes[0].Effects == (ESlateDrawEffect::PreMultipliedAlpha | ESlateDrawEffect::DisabledEffect));

	// Nothing ticks, once its scrollbar has faded. The collector leaves the texture, with the world and its viewport.
	EXPECT(Game.Rest());
	Stub::Collect();
	EXPECT(Stub::Objects.size() == 3);

	// The mouse.
	EXPECT(Game.Move(58, 132) && Game.UntilColour(58, 132, 0x1f57b8));
	EXPECT(Game.Until([&] { return Game.Cursor(58, 132).GetCursorType() == EMouseCursor::Hand; }));
	Game.Click(100, 130);
	EXPECT(Game.Until("message") == "{\"kind\":\"count\",\"count\":1}");
	EXPECT(Game.Widget->OnMouseButtonDoubleClick(Game.Geometry, Game.At(100, 130, EKeys::LeftMouseButton)).IsEventHandled() && Game.Release(100, 130));
	EXPECT(Game.Until("message") == "{\"kind\":\"count\",\"count\":2}");
	EXPECT(!Game.Press(100, 130, EKeys::ThumbMouseButton) && !Game.Release(100, 130, EKeys::RightMouseButton));
	// (Slate takes the mouse away: the button goes up, and nothing is clicked.)
	EXPECT(Game.Press(100, 130));
	Game.Widget->OnMouseCaptureLost(FCaptureLostEvent());
	EXPECT(!Game.Release(100, 130));
	Game.Frames(20);
	EXPECT(Game.Said.empty());

	// The keys. The last sign has another key's name than the one of its place.
	EXPECT(!InputMethods.Active);
	Game.Click(200, 180);
	EXPECT(Game.Until([] { return InputMethods.Active.IsValid(); }));
	FInputEvent Shift;
	Shift.bStubShift = true;
	EXPECT(Game.Type(TEXT("Z"), 0x06, TEXT("Z"), Shift) && Game.Type(TEXT("O"), 0x1F, TEXT("o")) && Game.Type(TEXT("E"), 0x0E, TEXT("\u00EB")));
	EXPECT(Game.Until("message", "Zo\xC3\xAB\"") == "{\"kind\":\"name\",\"name\":\"Zo\xC3\xAB\"}");
	EXPECT(Game.Until([&] { return Game.Cursor(200, 180).GetCursorType() == EMouseCursor::TextEditBeam; }));

	// An input method composes in two steps, and asks where its window goes.
	const TSharedRef<ITextInputMethodContext> Context = InputMethods.Active.ToSharedRef();
	constexpr auto Ending = ITextInputMethodContext::ECaretPosition::Ending;
	uint32 Begin = 9, Length = 9;
	auto Caret = ITextInputMethodContext::ECaretPosition::Beginning;
	FVector2D Place, Size;
	FString Part;
	Context->GetSelectionRange(Begin, Length, Caret);
	EXPECT(Begin == 0 && Length == 0 && Caret == Ending && Context->GetTextLength() == 0);
	EXPECT(!Context->IsReadOnly() && Context->GetWindow() && Context->GetCharacterIndexFromPoint(Place) == INDEX_NONE);
	Context->BeginComposition();
	Context->SetTextInRange(0, 0, TEXT("\u306B"));
	Context->UpdateCompositionRange(0, 1);
	Context->SetSelectionRange(1, 0, Ending);
	Context->SetTextInRange(0, 1, TEXT("\u306B\u307B"));
	Context->UpdateCompositionRange(0, 2);
	Context->SetSelectionRange(0, 2, Ending);
	Context->GetTextInRange(1, 1, Part);
	EXPECT(Part == TEXT("\u307B") && Context->GetTextLength() == 2 && Context->IsComposing());
	EXPECT(Game.Until([&] {
		return !Context->GetTextBounds(0, 2, Place, Size) && Place.X > 1100 && Place.X < 1400 && Place.Y > 650 && Place.Y < 710 && Size.Y > 5 && Size.Y < 40;
	}));
	Context->GetScreenBounds(Place, Size);
	EXPECT(Place.X == 1000 && Place.Y == 500 && Size.X == 480 && Size.Y == 400);
	Context->SetTextInRange(0, 2, TEXT("\u65E5\u672C"));
	Context->EndComposition();
	EXPECT(!Context->IsComposing() && Context->GetTextLength() == 0 && InputMethods.Notifier->Moves > 0);
	EXPECT(Game.Until("message", "Zo\xC3\xAB\xE6\x97\xA5\xE6\x9C\xAC\"") != "nothing");
	// (A panel of the system's gives a sign without composing.)
	Context->SetTextInRange(0, 0, TEXT("\U0001F438"));
	EXPECT(Game.Until("message", "\xF0\x9F\x90\xB8\"") != "nothing");

	// Copy and paste. Slate's Control is Command on a Mac.
	FInputEvent Control;
	Control.bStubControl = true;
	EXPECT(Game.Type(TEXT("A"), 0x00, TEXT(""), Control) && Game.Type(TEXT("C"), 0x08, TEXT(""), Control));
	EXPECT(Game.Until([] { return !Stub::Clipboard.IsEmpty(); }) && ToUtf8(Stub::Clipboard) == "Zo\xC3\xAB\xE6\x97\xA5\xE6\x9C\xAC\xF0\x9F\x90\xB8");
	Stub::Clipboard = TEXT("Ada");
	EXPECT(Game.Type(TEXT("V"), 0x09, TEXT(""), Control) && Game.Until("message") == "{\"kind\":\"name\",\"name\":\"Ada\"}");
	Stub::Clipboard.Empty();

	// The keys go elsewhere in the middle of a composition: what was composed is kept.
	Context->BeginComposition();
	Context->SetTextInRange(0, 0, TEXT("\u3042"));
	Game.Widget->OnFocusLost(FFocusEvent());
	EXPECT(!InputMethods.Active && InputMethods.Notifier->Cancels == 1 && Game.Until("message", "Ada\xE3\x81\x82") != "nothing");

	// The list scrolls by the wheel, and by a trackpad.
	const auto List = [&] {
		std::vector<uint32> Pixels;
		for (int32 X = 60; X < 300; ++X)
		{
			Pixels.push_back(Game.Pixel(X, 290));
		}
		return Pixels;
	};
	EXPECT(Game.Rest());
	std::vector<uint32> Before = List();
	FPointerEvent Wheel = Game.At(200, 290);
	Wheel.StubWheel = -1.0f;
	EXPECT(Game.Widget->OnMouseWheel(Game.Geometry, Wheel).IsEventHandled() && Game.Until([&] { return List() != Before; }));
	EXPECT(Game.Rest());
	Before = List();
	FPointerEvent Gesture = Game.At(200, 290);
	Gesture.StubGesture = EGestureEvent::Scroll;
	Gesture.StubDelta = FVector2f(0.0f, -13.0f);
	EXPECT(Game.Widget->OnTouchGesture(Game.Geometry, Gesture).IsEventHandled() && Game.Until([&] { return List() != Before; }));
	Gesture.StubGesture = EGestureEvent::Magnify;
	EXPECT(!Game.Widget->OnTouchGesture(Game.Geometry, Gesture).IsEventHandled());
	Game.Widget->OnMouseLeave(FPointerEvent());

	// Another screen, a part of a pixel, a fade. The last picture keeps its size until the new one is there, in a texture of its own.
	Game.Geometry.StubSize = FVector2f(480.4f, 400.0f);
	Game.Geometry.Scale = 2.0f;
	Game.Style.StubTint = FLinearColor(1.0f, 1.0f, 1.0f, 0.5f);
	Game.Paint();
	EXPECT(Game.Drawn.StubBoxes[0].Size.X == 480);
	EXPECT(Game.UntilColour(116, 264, 0x2f6fde));
	EXPECT(Game.Texture()->GetSizeX() == 962 && Game.Texture()->GetSizeY() == 800 && Game.Drawn.StubBoxes[0].Size.X == 481);
	EXPECT(std::abs(Game.Drawn.StubBoxes[0].Tint.R - 0.2176f) < 0.001f && Game.Drawn.StubBoxes[0].Tint.A == 0.5f);
	EXPECT(Stub::Collect() == 1);
	Game.Click(100, 130);
	EXPECT(Game.Until("message") == "{\"kind\":\"count\",\"count\":3}");

	// A slow render thread: pictures wait for it, and the last one comes.
	Stub::RenderThread.DelayInMs = 60;
	for (int32 Index = 0; Index < 12; ++Index)
	{
		Game.Move(Index % 2 ? 100 : 400, 130);
		Game.Frames(6);
	}
	Game.Widget->OnMouseLeave(FPointerEvent());
	EXPECT(Game.Rest() && Game.UntilColour(116, 264, 0x2f6fde));
	Stub::RenderThread.DelayInMs = 2;

	// Another page in its place: its title, a link out of it, and one that is not there.
	Page->SetDark(true);
	Page->SetVisible(false);
	Page->SetVisible(true);
	EXPECT(Page->OpenSources({ { TEXT("page.html"), TEXT("<!doctype html><title>Links</title><a href='https://example.com/there'>out</a>")
		TEXT("<style>body { margin: 0; background: #123456 } a { display: block; height: 100px }</style>")
		TEXT("<script>setTimeout(() => { document.title = 'Other' + matchMedia('(prefers-color-scheme: dark)').matches }, 50)</script>") } }));
	EXPECT(Game.Until("loaded") == "Links" && Game.Until("title") == "Othertrue" && Game.UntilColour(600, 700, 0x123456));
	Game.Click(20, 50);
	EXPECT(Game.Until("open") == "https://example.com/there");
	Page->OpenFolder(TEXT("/no/such/folder"));
	EXPECT(Game.Until("failed").find("/no/such/folder") != std::string::npos);

	// The widget goes while pictures are on their way to the texture, and a wake to the page.
	EXPECT(Page->OpenPage(TEXT("Page/index.html")) && Game.Until("message") == "{\"kind\":\"ready\"}");
	Stub::RenderThread.DelayInMs = 30;
	Game.Move(100, 130);
	Game.Drawn.StubBoxes.clear();
	Game.Widget.Reset();
	if (bThreaded)
	{
		Page.Reset();
	}
	Stub::Collect();
	EXPECT(InputMethods.Contexts == 0);
	Game.Frames(10);
	Stub::RenderThread.DelayInMs = 2;
}

/** What is held with a key, as the page has it. What the system or a gamepad wants is left to them. */
static void Modifiers()
{
	std::printf("keys and what is held with them\n");
	FGame Game;
	const TSharedPtr<FLilyFramePage> Page = Make(true);
	Game.Show(Page.ToSharedRef());
	Page->OpenSources({ { TEXT("page.html"), TEXT("<script>onkeydown = (e) =>")
		TEXT(" lilyframe.postMessage([e.key, e.shiftKey, e.ctrlKey, e.altKey, e.metaKey, e.repeat].join(' '))</script>") } });
	EXPECT(Game.Until("loaded") != "nothing");
	Game.Click(9, 9);
	const auto Held = [&](bool FInputEvent::*What) {
		FInputEvent Event;
		Event.*What = true;
		return Game.Type(TEXT("F2"), 0x78, TEXT(""), Event) ? Game.Until("message") : "refused";
	};
	const std::string Control = "\"F2 false true false false false\"", Meta = "\"F2 false false false true false\"";
	EXPECT(Held(&FInputEvent::bStubShift) == "\"F2 true false false false false\"");
	EXPECT(Held(&FInputEvent::bStubAlt) == "\"F2 false false true false false\"");
	EXPECT(Held(&FInputEvent::bStubRepeat) == "\"F2 false false false false true\"");
	FInputEvent Closing;
#if PLATFORM_MAC
	EXPECT(Held(&FInputEvent::bStubControl) == Meta && Held(&FInputEvent::bStubCommand) == Control);
	Closing.bStubControl = true;
	EXPECT(!Game.Type(TEXT("Q"), 0x0C, TEXT(""), Closing));
#else
	EXPECT(Held(&FInputEvent::bStubControl) == Control && Held(&FInputEvent::bStubCommand) == Meta);
	Closing.bStubAlt = true;
	EXPECT(!Game.Type(TEXT("F4"), 0, TEXT(""), Closing));
#endif
	EXPECT(!Game.Type(TEXT("Gamepad_FaceButton_Bottom"), 0, TEXT("")));
}

/** The page of UMG and of Blueprints. */
static void InUmg()
{
	std::printf("a page in UMG\n");
	{
		const TStrongObjectPtr<ULilyFrameWidget> Designed(NewObject<ULilyFrameWidget>());
		Designed->bStubDesigned = true;
		Designed->TakeWidget();
		EXPECT(!Designed->GetPage() && !Designed->Post(TEXT("1")) && !Designed->SetInt(TEXT("a"), 1));
	}
	{
		// The widget goes inside what its page says. The page stays with the object, for the next one.
		FGame Game;
		const TStrongObjectPtr<ULilyFrameWidget> Umg(NewObject<ULilyFrameWidget>());
		Umg->Source = TEXT("Page/index.html");
		Umg->OnMessage.StubAll.AddLambda([&](const FString&) {
			Game.Widget.Reset();
			Umg->ReleaseSlateResources(true);
		});
		Game.Hear(*Umg);
		EXPECT(Umg->Post(TEXT("{\"host\": \"UMG\"}")));
		Game.Take(*Umg);
		EXPECT(Game.Until("message") == "{\"kind\":\"ready\"}" && !Game.Widget && InputMethods.Contexts == 0);
		EXPECT(Umg->SetInt(TEXT("kept"), 5));
		Game.Take(*Umg);
		Game.Frames(20);
		EXPECT(Umg->GetInt(TEXT("kept")) == 5 && Game.Said.empty());

		// What no page is: opened later, the reason is told.
		Umg->Open(TEXT("None"));
		EXPECT(Game.Until("failed").find("a page is a .fletx or an .html file") != std::string::npos);
	}

	FGame Game;
	const TStrongObjectPtr<ULilyFrameWidget> Umg(NewObject<ULilyFrameWidget>());
	Umg->Html = TEXT("<script>lilyframe.provide({ heal: (by) => lilyframe.values.health += by, cost: (item) => lilyframe.app.price(item) })</script>");
	Game.Hear(*Umg);
	EXPECT(Umg->SetNumber(TEXT("half"), 0.5) && Umg->SetBool(TEXT("on"), true) && Umg->SetText(TEXT("name"), TEXT("Zo\u00EB \"x\"")));
	EXPECT(Umg->SetJson(TEXT("list"), TEXT("[1, {\"a\": null}]")) && !Umg->SetJson(TEXT("list"), TEXT("[1")));
	EXPECT(Umg->GetNumber(TEXT("half")) == 0.5 && Umg->GetBool(TEXT("on")) && ToUtf8(Umg->GetText(TEXT("name"))) == "Zo\xC3\xAB \"x\"");
	EXPECT(ToUtf8(Umg->GetJson(TEXT("list"))) == "[1,{\"a\":null}]");
	// (Past what a double holds.)
	EXPECT(Umg->SetInt(TEXT("health"), 9007199254740993) && Umg->GetInt(TEXT("health")) == 9007199254740993);

	// Calls both ways, and their numbers.
	Umg->SetInt(TEXT("health"), 10);
	EXPECT(Umg->Call(TEXT("heal"), TEXT("[5]")) == 1 && Game.Answer(1) == "15" && Game.Until("value") == "health=15");
	EXPECT(Umg->Call(TEXT("cost"), TEXT("[\"Sword\"]")) == 2 && Game.Answer(2).find("error: the widget has no On Call, for price") == 0);
	int32 Asked = 0;
	Umg->OnCall.StubAll.AddLambda([&](const FString& Name, const FString& Arguments, int32 Ask) {
		EXPECT(ToUtf8(Name) == "price" && ToUtf8(Arguments) == "[\"Sword\"]");
		Asked = Ask;
	});
	Umg->Call(TEXT("cost"), TEXT("[\"Sword\"]"));
	EXPECT(Game.Until([&] { return Asked > 0; }) && Umg->Answer(Asked, TEXT("250")) && Game.Answer(3) == "250");
	Asked = 0;
	Umg->Call(TEXT("cost"), TEXT("[\"Sword\"]"));
	EXPECT(Game.Until([&] { return Asked > 0; }) && Umg->AnswerError(Asked, TEXT("closed")) && Game.Answer(4).find("closed") != std::string::npos);
	EXPECT(!Umg->Answer(-1, TEXT("1")));

	// (Two names in one text would be two for the library.)
	EXPECT(!Umg->Allow(TEXT("https://example.com"), { TEXT("buy sell") }, {}) && Logged("\"buy sell\" is not the name of a function or a value"));
	EXPECT(!Umg->Allow(TEXT("https://example.com"), {}, { TEXT("gold"), TEXT("") }) && Logged("\"\" is not the name of a function or a value"));
}

/** The game ends a page inside what the page calls: in a function of the game's, in one that answers later, in an answer. */
static void Ends(bool bThreaded)
{
	std::printf("a page that ends inside its own calls, %s\n", Where(bThreaded));
	const TArray<TPair<FString, FString>> Files = { { TEXT("page.html"),
		TEXT("<button data-call=use style='position: absolute; left: 0; top: 0; width: 90px; height: 90px'>x</button>")
		TEXT("<script>lilyframe.provide({ now: () => 1 }); setTimeout(() => lilyframe.app.later().catch(() => 0), 1)</script>") } };
	int32 Calls = 0;
	{
		FGame Game;
		const TSharedPtr<FLilyFramePage> Page = Make(bThreaded);
		Game.Show(Page.ToSharedRef());
		Page->Define(TEXT("use"), [&](const FArguments&) {
			++Calls;
			Page->Close();
			return nullptr;
		});
		Page->OpenSources(Files);
		EXPECT(Game.Until("loaded") != "nothing");
		Game.Click(40, 40);
		EXPECT(Game.Until([&] { return Calls == 1; }));
		Game.Frames(20);
		EXPECT(!Page->GetView() && !Page->SetInt(TEXT("a"), 1) && !Page->OpenPage(TEXT("x")) && !Page->Call(TEXT("now")));
		Game.Paint();
		EXPECT(!Game.Press(5, 5));
	}
	{
		FGame Game;
		TSharedPtr<FLilyFramePage> Page = Make(bThreaded);
		Game.Show(Page.ToSharedRef());
		Page->DefineAsync(TEXT("later"), [&](const FArguments&, const FLilyFrameAnswer& Answer) {
			++Calls;
			Game.Widget.Reset();
			Page.Reset();
			Answer.Give(nullptr);
		});
		Page->OpenSources(Files);
		EXPECT(Game.Until([&] { return Calls == 2; }));
		Game.Frames(20);
	}
	{
		FGame Game;
		const TSharedPtr<FLilyFramePage> Page = Make(bThreaded);
		Game.Show(Page.ToSharedRef());
		Page->OpenSources(Files);
		Page->Call(TEXT("now"), {}, [&](const TSharedPtr<FJsonValue>& Value, const FString& Error) {
			++Calls;
			EXPECT(Value && Value->AsNumber() == 1 && Error.IsEmpty());
			Page->Close();
		});
		EXPECT(Game.Until([&] { return Calls == 3; }));
		Game.Frames(20);
		EXPECT(!Page->GetView());
	}
}

/** Over the game: where the page has painted nothing, the mouse is the game's. */
static void Transparent()
{
	std::printf("a transparent page\n");
	FGame Game;
	const TSharedPtr<FLilyFramePage> Page = Make(true, true);
	Game.Show(Page.ToSharedRef());
	Page->OpenSources({ { TEXT("page.html"), TEXT("<style>body { margin: 0 } div { width: 100px; height: 100px; background: #f00; cursor: pointer }</style>")
		TEXT("<div onclick=\"lilyframe.postMessage('hit')\"></div>") } });
	EXPECT(Game.UntilColour(50, 50, 0xff0000) && Game.Pixel(200, 200) == 0);
	Game.Click(50, 50);
	EXPECT(Game.Until("message") == "\"hit\"");
	EXPECT(Game.Until([&] { return Game.Cursor(50, 50).GetCursorType() == EMouseCursor::Hand; }) && !Game.Cursor(200, 200).IsEventHandled());
	EXPECT(!Game.Move(200, 200) && !Game.Press(200, 200) && !Game.Widget->OnMouseWheel(Game.Geometry, Game.At(200, 200)).IsEventHandled());
	// (A drag that began on the page stays the page's.)
	EXPECT(Game.Press(50, 50) && Game.Move(200, 200) && Game.Release(200, 200));
}

/** A process that draws nothing, a server's: the page runs, and its pictures are given back. */
static void Undrawn()
{
	std::printf("a page nobody draws\n");
	Stub::bDraws = false;
	FGame Game;
	const TSharedPtr<FLilyFramePage> Page = Make(true);
	Game.Show(Page.ToSharedRef());
	Page->OpenFolder(TEXT("Page"));
	EXPECT(Game.Until("message") == "{\"kind\":\"ready\"}");
	for (int32 Index = 0; Index < 10; ++Index)
	{
		Game.Click(100, 130);
		EXPECT(Game.Until("message") != "nothing");
	}
	Stub::bDraws = true;
}

/** A page that never stops talking: the frames of the game go on. */
static void Flood()
{
	std::printf("a page that never stops talking\n");
	FGame Game;
	const TSharedPtr<FLilyFramePage> Page = Make(true);
	Game.Show(Page.ToSharedRef());
	Page->OpenSources({ { TEXT("page.html"), TEXT("<script>setInterval(() => { try { for (;;) lilyframe.postMessage(1) } catch { } }, 1)</script>") } });
	size_t Most = 0;
	for (int32 Index = 0; Index < 200; ++Index)
	{
		Game.Said.clear();
		Game.Frame();
		Most = std::max(Most, Game.Said.size());
	}
	EXPECT(Most > 0 && Most <= 1024);
}

/** The examples in HTML, as a game would begin them. */
static void Examples()
{
	std::printf("the examples\n");
	{
		FGame Game;
		const TStrongObjectPtr<APageExample> Hud(NewObject<APageExample>());
		std::vector<TSharedRef<SWidget>>& Shown = Hud->GetWorld()->GetGameViewport()->StubWidgets;
		const TStrongObjectPtr<APlayerController> Player(NewObject<APlayerController>());
		Hud->PlayerOwner = Player.Get();
		Hud->StubBegin();
		EXPECT(Shown.size() == 1 && Player->bStubCursor);
		Game.Widget = StaticCastSharedRef<SLilyFrameView>(Shown[0]);
		EXPECT(Game.Until([] { return Logged("The page says {\"kind\":\"ready\"}"); }));
		Game.Click(100, 130);
		EXPECT(Game.Until([] { return Logged("The page says {\"kind\":\"count\",\"count\":1}"); }) && Game.Rest());
		Game.Save("example-page.bmp");
		Hud->StubEnd();
		EXPECT(Shown.empty());
	}
	{
		FGame Game(300, 260);
		const TStrongObjectPtr<UMenuExample> Menu(NewObject<UMenuExample>());
		Menu->Initialize();
		Game.Take(*Menu);
		EXPECT(Game.Until([&] { return Game.Texture() && Game.Texture()->GetSizeX() == 300; }) && Game.Rest());
		Game.Click(189, 118);
		EXPECT(Game.Until([] { return std::abs(FApp::StubVolume - 0.4f) < 0.001f; }) && Game.Rest());
		Game.Save("example-menu.bmp");
		Game.Click(249, 173);
		EXPECT(Game.Until([&] { return Menu->bStubRemoved; }) && Menu->StubSaved == 1);
	}
}

static std::string Read(const std::string& File)
{
	std::ostringstream Text;
	Text << std::ifstream(File).rdbuf();
	return Text.str();
}

static void Write(const std::string& File, const std::string& Text)
{
	EXPECT((std::ofstream(File) << Text).good());
}

/** The examples in Froglet, a mistake in a page, and a page that waits for a Blueprint's answer. */
static void InFroglet()
{
	std::printf("the examples in Froglet\n");
	{
		FGame Game(300, 260, 2);
		const TStrongObjectPtr<AHudExample> Hud(NewObject<AHudExample>());
		std::vector<TSharedRef<SWidget>>& Shown = Hud->GetWorld()->GetGameViewport()->StubWidgets;
		const TStrongObjectPtr<APlayerController> Player(NewObject<APlayerController>());
		Hud->PlayerOwner = Player.Get();
		Hud->StubBegin();
		Game.Widget = StaticCastSharedRef<SLilyFrameView>(Shown[0]);
		EXPECT(Game.UntilColour(40, 98, 0xf5a524) && Game.Rest());
		// (A potion: 25 and 20 are above the 30 where the bar changes its colour.)
		Game.Click(40, 118);
		EXPECT(Game.UntilColour(40, 98, 0xe5484d) && Game.Rest());
		Game.Save("example-hud.bmp");
		Hud->SetHealth(10);
		EXPECT(Game.UntilColour(40, 98, 0xf5a524) && !Game.Press(290, 250));
		Hud->StubEnd();
		Game.Frame();
		EXPECT(Shown.empty() && !Game.Press(40, 118));
	}
	{
		FGame Game;
		const TStrongObjectPtr<ARulesExample> Rules(NewObject<ARulesExample>());
		Rules->StubBegin();
		EXPECT((Logged("Level 1, strikes: 7 ") || Logged("Level 1, strikes: 14 ")) && Logged("Level 3, strikes: ") && Rules->Strike(10, 0) >= 40);
		EXPECT(Game.Until([] { return Logged("The page's console: level 4"); }));
	}

	std::printf("mistakes in Froglet\n");
	{
		FGame Game;
		const TSharedPtr<FLilyFramePage> Page = Make(true);
		Game.Show(Page.ToSharedRef());
		EXPECT(Page->OpenPage(TEXT("Hud/hud.fletx")) && Page->SetInt(TEXT("health"), 40) && Game.Until("loaded") != "nothing");
		EXPECT(!Page->SetInt(TEXT("helth"), 1) && Logged("the page has no value helth: health?") && !Page->SetText(TEXT("health"), TEXT("x")));
		EXPECT(ToUtf8(Page->Describe()).find("List<Item>") != std::string::npos);

		// A mistake that is saved is told, and the page stays. One that is opened again fails, until it is mended.
		const std::string File = ToUtf8(FPaths::ProjectContentDir()) + "Hud/hud.fletx", Good = Read(File);
		std::string Bad = Good;
		Bad.replace(Bad.find("{health()}"), 10, "{helth()}");
		Write(File, Bad);
		EXPECT(Game.Until([] { return Logged("hud.fletx:49:"); }));
		double Health = 0;
		Page->Call(TEXT("heal"), LilyFrame::List(5), [&](const TSharedPtr<FJsonValue>& Now, const FString&) { Health = Now ? Now->AsNumber() : -1; });
		EXPECT(Game.Until([&] { return Health != 0; }) && Health == 45);
		Page->OpenPage(TEXT("Hud/hud.fletx"));
		EXPECT(Game.Until("failed").find("hud.fletx:49:") != std::string::npos);
		Write(File, Good);
		EXPECT(Game.Until("loaded") != "nothing");

		FString Why;
		EXPECT(!FLilyFramePage::OpenScript(TEXT("Rules/none.flet"), &Why) && ToUtf8(Why).find("none.flet is not there") != std::string::npos);
	}

	std::printf("a page in UMG that waits for its answers\n");
	{
		FGame Game(300, 260);
		const TStrongObjectPtr<ULilyFrameWidget> Umg(NewObject<ULilyFrameWidget>());
		Umg->Source = TEXT("Hud/hud.fletx");
		Umg->Functions = { TEXT("price") };
		Umg->bTransparent = true;
		int32 Prices = 0, Uses = 0;
		Umg->OnCall.StubAll.AddLambda([&](const FString& Name, const FString& Arguments, int32 Ask) {
			EXPECT(ToUtf8(Arguments) == "[\"Sword\"]");
			if (Name == TEXT("price"))
			{
				++Prices;
				EXPECT(Ask == -1 && Umg->Answer(Ask, TEXT("250")));
			}
			else
			{
				++Uses;
				EXPECT(Name == TEXT("use") && Ask == 0);
			}
		});
		EXPECT(Umg->SetInt(TEXT("health"), 25) && Umg->SetJson(TEXT("items"), TEXT("[{\"name\":\"Sword\",\"count\":1,\"rank\":\"epic\"}]")));
		Game.Take(*Umg);
		EXPECT(Game.UntilColour(20, 49, 0xf5a524) && Prices > 0 && Game.Rest());
		Game.Click(40, 80);
		EXPECT(Game.Until([&] { return Uses == 1; }));
		EXPECT(Umg->SetStyle(TEXT("color.low"), TEXT("#00ff00")) && Game.UntilColour(20, 49, 0x00ff00));
	}
}

/** The address of a site of this program's own, as the library tells it. (site_open gives it with a scheme in capitals.) */
static std::string OpenSite()
{
	return "http" + std::string(site_open()).substr(4);
}

/** A page of the web in Slate, then a page of the game's in its place. */
static void Web(const std::string& Address)
{
	std::printf("a page of the web\n");
	FGame Game;
	const TSharedPtr<FLilyFramePage> Page = Make(true);
	Game.Show(Page.ToSharedRef());
	EXPECT(Page->OpenPage(FromUtf8("HTTP" + Address.substr(4))) && Page->GetAddress().IsEmpty());
	Game.Paint();
	EXPECT(Game.Until("address") == Address && ToUtf8(Page->GetAddress()) == Address && Game.Until("loaded") == "Shop");
	EXPECT(Game.UntilColour(150, 100, 0xc80000));
	Game.Click(150, 100);
	EXPECT(Game.UntilColour(150, 100, 0x00c800) && Game.Until([] { return site_was_asked("/clicked") != 0; }) && !site_was_asked("/given"));

	// What does not come leaves the page there, and its address.
	EXPECT(!Page->OpenPage(TEXT("Page/none.html")) && Game.Until("failed").find("none.html") != std::string::npos && ToUtf8(Page->GetAddress()) == Address);
	EXPECT(Page->OpenPage(TEXT("http://127.0.0.1:1/")) && Game.Until("failed").find("127.0.0.1:1") != std::string::npos && ToUtf8(Page->GetAddress()) == Address);
	EXPECT(Page->OpenPage(TEXT("Page/index.html")) && Game.Until("address").empty() && Page->GetAddress().IsEmpty());
	EXPECT(Game.Until("loaded") == "LilyFrame anywhere" && Game.UntilColour(58, 132, 0x2f6fde));
}

/** A site that Sites, then the page itself, give something of the game's; and another that has nothing. */
static void BoundSite(const std::string& First, const std::string& Second)
{
	std::printf("a site bound to the game\n");
	const auto OriginOf = [](const std::string& Address) { return FromUtf8(Address.substr(0, Address.find("/shop"))); };
	const FString Shop = OriginOf(First), Other = OriginOf(Second);
	FGame Game;
	const TStrongObjectPtr<ULilyFrameWidget> Umg(NewObject<ULilyFrameWidget>());
	Umg->Source = FromUtf8(First);
	FLilyFrameSite Site;
	Site.Origin = Shop;
	Site.Functions = { TEXT("buy") };
	Site.Values = { TEXT("gold") };
	Umg->Sites = { Site };
	int32 Bought = 0;
	Umg->OnCall.StubAll.AddLambda([&](const FString& Name, const FString& Arguments, int32 Ask) {
		EXPECT(ToUtf8(Name) == "buy" && ToUtf8(Arguments) == "[\"Potion\"]" && Umg->Answer(Ask, TEXT("\"Sold\"")));
		++Bought;
	});
	Game.Hear(*Umg);
	const auto Run = [&](const std::string& Script, const FString& Origin = FString()) { return Game.Answer(Umg->Run(FromUtf8(Script), Origin)); };
	const std::string Buy = "lilyframe.app.buy('Potion').catch(() => 'refused')";

	Game.Take(*Umg);
	EXPECT(Umg->SetInt(TEXT("gold"), 100) && Game.Until("address") == First && ToUtf8(Umg->Address) == First);
	EXPECT(!Umg->bCanGoBack && !Umg->bCanGoForward && !Umg->GoBack());
	EXPECT(Run(Buy, Shop) == "\"Sold\"" && Bought == 1 && Run("lilyframe.values.gold") == "100");
	// (Refused, a name that would be two changes nothing of what the site has.)
	EXPECT(!Umg->Allow(Shop, { TEXT("buy sell") }, {}) && Run(Buy) == "\"Sold\"" && Bought == 2);
	EXPECT(Umg->Run(TEXT("1"), Other) == 0 && Run("nothing.at.all").find("error: ") == 0);
	EXPECT(Run("lilyframe.provide({ discount: (n) => n + 1 }); lilyframe.postMessage('hello'); 0") == "0" && Game.Until("message") == "\"hello\"");
	EXPECT(Game.Answer(Umg->Call(TEXT("discount"), TEXT("[25]"))) == "26");

	// The user goes to the other site, which has nothing until it is allowed; then back.
	Run("document.body.innerHTML = `<a href='" + Second + "' style='position: absolute; inset: 0'>there</a>`; 0");
	Game.Click(20, 20);
	EXPECT(Game.Until("address") == Second && Umg->bCanGoBack && !Umg->bCanGoForward && Run("typeof lilyframe", Other) == "\"undefined\"");
	EXPECT(Umg->Allow(Other, {}, {}) && Umg->Reload() && Game.Until([&] { return Run("typeof lilyframe") == "\"object\""; }));
	EXPECT(Umg->GoBack() && Game.Until("address", First) == First && !Umg->bCanGoBack && Umg->bCanGoForward);

	// Taken out of the screen and put there again, it is the same page, with the same site. What is taken back stays so.
	const auto BuildAgain = [&] {
		Game.Widget.Reset();
		Umg->ReleaseSlateResources(true);
		Game.Frames(20);
		Game.Said.clear();
		Game.Take(*Umg);
	};
	BuildAgain();
	EXPECT(Run(Buy, Shop) == "\"Sold\"" && Bought == 3 && Run("lilyframe.values.gold") == "100" && Game.Said.empty());
	EXPECT(Umg->Disallow(Shop) && Run(Buy) == "\"refused\"");
	BuildAgain();
	EXPECT(Run(Buy) == "\"refused\"" && Bought == 3);
	EXPECT(Umg->GoForward() && Game.Until("address") == Second && Umg->bCanGoBack && !Umg->Stop());

	// In C++, with a function of the page's.
	const TSharedPtr<FLilyFramePage> Page = Umg->GetPage();
	Page->Define(TEXT("buy"), [&](const FArguments& Arguments) { return LilyFrame::Value(Arguments.Num()); });
	EXPECT(Page->Allow(Other, { TEXT("buy") }) && !Page->Allow(TEXT("example.com")) && Page->Reload());
	EXPECT(Game.Until([&] { return Run("typeof lilyframe.app.buy") == "\"function\""; }));
	double Given = 0;
	Page->Run(TEXT("lilyframe.app.buy(1, 2, 3)"), Other, [&](const TSharedPtr<FJsonValue>& Value, const FString&) { Given = Value ? Value->AsNumber() : -1; });
	EXPECT(Game.Until([&] { return Given != 0; }) && Given == 3 && Bought == 3);
	Game.Said.clear();
	Umg->Open(TEXT("Page/index.html"));
	EXPECT(Game.Until("address").empty() && !Umg->bCanGoBack && !Umg->bCanGoForward && !Umg->GoBack());
}

/** The plugin's module (IMPLEMENT_MODULE). */
extern IModuleInterface& StubLilyFrameModule();

int main(int Count, char** Arguments)
{
	if (Count != 5)
	{
		return 2;
	}
	std::setvbuf(stdout, nullptr, _IOLBF, 0);
	Stub::Project = FromUtf8(Arguments[1]);
	const std::string Frog = Arguments[3];
	FGame::Pictures = Arguments[4];
	FSlateApplication::Get().StubInputMethods = &InputMethods;
	LilyFrame::SetFrogFile(FromUtf8(Frog));
	const TStrongObjectPtr<UWorld> World(NewObject<UWorld>());
	World->StubViewport = NewObject<UGameViewportClient>(World.Get());
	AActor::StubWorld = World.Get();

	Missing(FromUtf8(Arguments[2]));
	InSlate(true);
	InSlate(false);
	Modifiers();
	InUmg();
	Ends(true);
	Ends(false);
	Transparent();
	Undrawn();
	Flood();
	Examples();
	if (Frog.empty())
	{
		std::printf("the examples and the mistakes in Froglet: not checked, there is no frog here\n");
	}
	else
	{
		InFroglet();
	}
	const std::string First = OpenSite(), Second = OpenSite();
	if (Make(true)->OpenPage(FromUtf8(First)))
	{
		Web(First);
		BoundSite(First, Second);
	}
	else
	{
		std::printf("pages of the web: not checked, %s\n", Stub::Logged.back().c_str());
	}

	Stub::RenderThread.Flush();
	Stub::Collect();
	StubLilyFrameModule().ShutdownModule();
	EXPECT(!Logged("has not ended") && InputMethods.Contexts == 0 && Stub::Objects.size() == 2);
	std::printf("%d checks, %d failed\n", Checks, Failures);
	if (Failures != 0)
	{
		std::printf("what was logged:\n");
		for (const std::string& Line : Stub::Logged)
		{
			std::printf("  %s\n", Line.c_str());
		}
	}
	return Failures != 0;
}
