#pragma once

// A LilyFrame page bound to its program, with nothing of Unreal's. FLilyFramePage and SLilyFrameView stand on it, and are what a
// game uses; check/check.cpp runs it alone with the real library.

#include "lilyframe_embed.h"

#include <algorithm>
#include <atomic>
#include <chrono>
#include <condition_variable>
#include <cstdint>
#include <deque>
#include <exception>
#include <functional>
#include <map>
#include <memory>
#include <mutex>
#include <set>
#include <string>
#include <string_view>
#include <thread>
#include <utility>
#include <vector>

#define LILYFRAME_FUNCTIONS(DO) \
	DO(last_error) DO(init) DO(view_create) DO(view_destroy) DO(view_open) DO(view_open_sources) DO(view_load_folder) \
	DO(view_load_file) DO(view_load_html) DO(view_update) DO(view_wait) DO(view_resize) DO(view_focus) DO(view_visible) \
	DO(view_color_scheme) DO(view_set) DO(view_set_int) DO(view_set_number) DO(view_set_bool) DO(view_set_text) DO(view_get) \
	DO(view_get_int) DO(view_get_number) DO(view_get_text) DO(view_call) DO(view_result) DO(view_define) DO(view_answer) \
	DO(view_style) DO(view_describe) DO(reply_json) DO(reply_error) DO(reply_later) DO(view_acquire) DO(view_release) \
	DO(view_alpha_at) DO(view_poll) DO(view_pointer) DO(view_wheel) DO(view_key) DO(view_text) DO(view_compose) \
	DO(view_clipboard) DO(view_post) DO(view_allow) DO(view_run) DO(view_go) DO(key_from_name)

/** What a call that failed says; false when it did not fail. */
struct FLilyFrameError
{
	uint32_t Status = LFE_OK;
	std::string Text;

	explicit operator bool() const { return Status != LFE_OK; }
};

/** The library's functions, found by their names in the file that was loaded. It outlives every view and every picture. */
struct FLilyFrameLibrary
{
#define LILYFRAME_DECLARE(Name) decltype(&lfe_##Name) Name = nullptr;
	LILYFRAME_FUNCTIONS(LILYFRAME_DECLARE)
#undef LILYFRAME_DECLARE

	/** Fills the table with what Find gives for each name. Returns why the library cannot be used; empty when it can. */
	template <class FFind>
	std::string Bind(FFind&& Find)
	{
		const auto Version = reinterpret_cast<decltype(&lfe_abi_version)>(Find("lfe_abi_version"));
		if (!Version)
		{
			return "it has no function lfe_abi_version";
		}
		if (const uint32_t Found = Version(); Found != LFE_ABI_VERSION)
		{
			return "its interface has version " + std::to_string(Found) + ", this plugin needs " + std::to_string(LFE_ABI_VERSION);
		}
#define LILYFRAME_FIND(Name) \
		Name = reinterpret_cast<decltype(Name)>(Find("lfe_" #Name)); \
		if (!Name) \
		{ \
			return "it has no function lfe_" #Name; \
		}
		LILYFRAME_FUNCTIONS(LILYFRAME_FIND)
#undef LILYFRAME_FIND
		return {};
	}

	/** What the last call of this thread says, when Status is a failure. */
	FLilyFrameError Say(uint32_t Status) const
	{
		return Status == LFE_OK || Status == LFE_NOTHING ? FLilyFrameError() : Failed(Status);
	}

	FLilyFrameError Failed(uint32_t Status) const
	{
		// (Cut there: a build may have a lot to say, and LFE_EVENT_LOAD_FAILED says it all.)
		char Sentence[4096] = {};
		last_error(Sentence, sizeof(Sentence), nullptr);
		return { Status, Sentence };
	}

	/** Runs on a thread of its own a call that waits for pages: a page may itself be waiting for the program's thread. */
	template <class FWork>
	void Apart(FWork Work) const
	{
		{
			const std::lock_guard<std::mutex> Lock(Mutex);
			++Running;
		}
		std::thread([this, Work = std::move(Work)]() mutable {
			Work();
			const std::lock_guard<std::mutex> Lock(Mutex);
			--Running;
			Ended.notify_all();
		}).detach();
	}

	/** Waits for those calls, before the program ends. False when they take longer. */
	bool Finish(std::chrono::milliseconds Time) const
	{
		std::unique_lock<std::mutex> Lock(Mutex);
		return Ended.wait_for(Lock, Time, [this] { return Running == 0; });
	}

private:
	mutable std::mutex Mutex;
	mutable std::condition_variable Ended;
	mutable int Running = 0;
};

class FLilyFrameView;

/** What a view shares with its page's thread. It outlives the view, until the library has ended the page. */
struct FLilyFrameHost
{
	/** The answer to a call the page waits for, its thread standing still. Under the host's lock. */
	struct FHeld
	{
		bool bDone = false;
		bool bFailed = false;
		std::string Text;
	};

	/** The page calls a function of the program's: its name, a JSON array, and how it is answered. */
	struct FCall
	{
		std::string Name;
		std::string Arguments;
		/** The library's number for an answer that comes when it likes. */
		uint32_t Ask = 0;
		/** The page waits for this answer. Neither: it wants none. */
		std::shared_ptr<FHeld> Held;
	};

	/** As many calls wait for the program as the library itself keeps. */
	static constexpr size_t MostCalls = 4096;

	FLilyFrameHost(const FLilyFrameLibrary& InLibrary, FLilyFrameView& InView, bool bInThreaded, std::function<void()> InOnWake)
		: Library(InLibrary)
		, View(InView)
		, bThreaded(bInThreaded)
		, OnWake(std::move(InOnWake))
	{
	}

	/** Tells the program that there is something for it, unless its view has ended. */
	void Ring()
	{
		const std::lock_guard<std::mutex> Lock(WakeMutex);
		if (!bDeaf && OnWake)
		{
			OnWake();
		}
	}

	/** From here on nothing of the program's is called, and a page that waits for it goes on with an error. */
	void Close()
	{
		{
			const std::lock_guard<std::mutex> Lock(WakeMutex);
			bDeaf = true;
		}
		const std::lock_guard<std::mutex> Lock(Mutex);
		bClosed = true;
		Calls.clear();
		Changed.notify_all();
	}

	/** The page calls (lfe_function), on its own thread. */
	static void Called(void* Context, const char* Name, const char* Arguments, uint32_t Length, lfe_reply* Reply) noexcept;

	const FLilyFrameLibrary& Library;
	FLilyFrameView& View;
	const bool bThreaded;
	lfe_view Number = 0;

	std::mutex Mutex;
	std::condition_variable Changed;
	std::deque<FCall> Calls;
	/** Names of functions for the page's thread to give the library, while it stands in Called. */
	std::vector<std::string> Names;
	bool bStanding = false;
	bool bClosed = false;
	/** The page has something else than a call: it is not about to make another. */
	std::atomic<bool> bSpoke = false;

private:
	std::mutex WakeMutex;
	const std::function<void()> OnWake;
	bool bDeaf = false;
};

/** How a function of the program's answers the page: once, from any thread. A copy answers the same call. */
class FLilyFrameReply
{
public:
	FLilyFrameReply() = default;
	FLilyFrameReply(std::shared_ptr<FLilyFrameHost> InHost, const FLilyFrameHost::FCall& Call)
		: Host(std::move(InHost))
		, Ask(Call.Ask)
		, Held(Call.Held)
	{
	}

	/** What FLilyFrameView::Answer takes in place of this; 0: the page wants no answer; -1: it waits, the function answers now. */
	int32_t GetNumber() const { return Held ? -1 : static_cast<int32_t>(Ask); }

	/** An answer that is not JSON is an error here, and in the page. */
	FLilyFrameError Give(const std::string& Json) const { return Answer(Json, false); }

	/** An error, thrown where the page called. */
	FLilyFrameError Fail(const std::string& Why) const { return Answer(Why, true); }

private:
	FLilyFrameError Answer(const std::string& Text, bool bFailed) const;

	std::shared_ptr<FLilyFrameHost> Host;
	uint32_t Ask = 0;
	std::shared_ptr<FLilyFrameHost::FHeld> Held;
};

/**
 * A page or a script, its picture, and what it shares with the program. Texts are UTF-8, values JSON. The thread that made it is
 * the program's: it makes the calls, and the program's functions run there, whatever thread runs the page. A call on a view
 * destroyed is an error, and nothing worse.
 */
class FLilyFrameView
{
public:
	/** A function of the program's: Arguments is a JSON array. */
	using FFunction = std::function<void(const std::string& Name, const std::string& Arguments, const FLilyFrameReply& Reply)>;
	/** The answer of a function of the page's, or why there is none. */
	using FThen = std::function<void(const std::string& Json, const FLilyFrameError& Error)>;

	/**
	 * A view without a page; null, and OutError, when it cannot be made. OnWake (none: the application polls) says that there
	 * is something to serve, to poll, to acquire or to update: it comes from any thread, and may only tell the application's own
	 * loop.
	 */
	static std::unique_ptr<FLilyFrameView> Create(
		const FLilyFrameLibrary& InLibrary, lfe_view_options Options, std::function<void()> OnWake, FLilyFrameError& OutError)
	{
		std::unique_ptr<FLilyFrameView> View(new FLilyFrameView(InLibrary, Options, std::move(OnWake)));
		Options.size = sizeof(Options);
		Options.wake = [](void* Context, lfe_view) noexcept
		{
			FLilyFrameHost& Host = *static_cast<FLilyFrameHost*>(Context);
			Host.bSpoke = true;
			Host.Changed.notify_all();
			Host.Ring();
		};
		Options.context = View->Host.get();
		OutError = InLibrary.Say(InLibrary.view_create(LFE_ABI_VERSION, &Options, &View->Number));
		View->Host->Number = View->Number;
		return OutError ? nullptr : std::move(View);
	}

	FLilyFrameView(const FLilyFrameView&) = delete;
	FLilyFrameView& operator=(const FLilyFrameView&) = delete;

	~FLilyFrameView()
	{
		// A page that updates on another thread cannot end here. It stays, and what it calls must still be there.
		if (Destroy())
		{
			Host->Close();
			new std::shared_ptr<FLilyFrameHost>(Host);
		}
	}

	/**
	 * Ends the page: from then on nothing of the program's is called. One with a thread of its own ends there, a little later:
	 * nobody waits for its turn. Destroyed already, it does nothing.
	 */
	FLilyFrameError Destroy()
	{
		if (Number == 0)
		{
			return {};
		}
		if (Host->bThreaded)
		{
			Host->Close();
			Library.Apart([Kept = Host] { Kept->Library.view_destroy(Kept->Number); });
		}
		else if (FLilyFrameError Error = Say(Library.view_destroy(Number)))
		{
			return Error;
		}
		Host->Close();
		Number = 0;
		return {};
	}

	const FLilyFrameLibrary& GetLibrary() const { return Library; }

	// ---- Which page. ----

	/**
	 * A page or a script of the program's own, bound to it: a .fletx, .html or .flet file, or a folder, by its absolute path. Or a
	 * page of the web, by its address (https://example.com), which has nothing of the program's but by Allow.
	 */
	FLilyFrameError Open(const std::string& Path)
	{
		const bool bAddress = IsAddress(Path);
		// (An own page that is there has them until the site takes its place.)
		GiveFunctions(!bAddress || (bGiven && bAsked));
		return Asked(Library.view_open(Number, Path.c_str()), bAddress);
	}

	static bool IsAddress(const std::string& Path)
	{
		std::string Start = Path.substr(0, 8);
		std::transform(Start.begin(), Start.end(), Start.begin(), [](char Letter) { return Letter >= 'A' && Letter <= 'Z' ? char(Letter + 32) : Letter; });
		return Start.rfind("http://", 0) == 0 || Start == "https://";
	}

	/** The same from texts, a name and a text each, the page first. */
	FLilyFrameError OpenSources(const std::vector<std::pair<std::string, std::string>>& Files)
	{
		std::vector<lfe_source> Sources;
		for (const auto& [Name, Text] : Files)
		{
			Sources.push_back({ Name.c_str(), Text.data(), Length(Text), 0 });
		}
		GiveFunctions(true);
		return Asked(Library.view_open_sources(Number, Sources.data(), static_cast<uint32_t>(Sources.size())));
	}

	/** Folder is absolute, and all the page may read; Page is in it: "index.html", "docs/a.html?x=1#y". */
	FLilyFrameError LoadFolder(const std::string& Folder, const std::string& Page)
	{
		GiveFunctions(true);
		return Asked(Library.view_load_folder(Number, Folder.c_str(), Page.c_str()));
	}
	FLilyFrameError LoadFile(const std::string& File)
	{
		GiveFunctions(true);
		return Asked(Library.view_load_file(Number, File.c_str()));
	}
	FLilyFrameError LoadHtml(std::string_view Html)
	{
		GiveFunctions(true);
		return Asked(Library.view_load_html(Number, Html.data(), Length(Html)));
	}

	// ---- What the page and the program share. ----

	FLilyFrameError Set(const std::string& Name, std::string_view Json)
	{
		return Say(Library.view_set(Number, Name.c_str(), Json.data(), Length(Json)));
	}

	FLilyFrameError SetInt(const std::string& Name, int64_t Value) { return Say(Library.view_set_int(Number, Name.c_str(), Value)); }
	FLilyFrameError SetNumber(const std::string& Name, double Value) { return Say(Library.view_set_number(Number, Name.c_str(), Value)); }
	FLilyFrameError SetBool(const std::string& Name, bool bValue) { return Say(Library.view_set_bool(Number, Name.c_str(), bValue)); }
	FLilyFrameError SetText(const std::string& Name, std::string_view Value)
	{
		return Say(Library.view_set_text(Number, Name.c_str(), Value.data(), Length(Value)));
	}

	/** The last value, the program's or the page's; empty when there is none yet. */
	FLilyFrameError Get(const std::string& Name, std::string& OutJson) const
	{
		return Read(OutJson, [&](char* To, uint32_t Room, uint32_t* Needed) { return Library.view_get(Number, Name.c_str(), To, Room, Needed); });
	}
	/** (A bool is 0 or 1.) */
	FLilyFrameError GetInt(const std::string& Name, int64_t& OutValue) const { return Say(Library.view_get_int(Number, Name.c_str(), &OutValue)); }
	FLilyFrameError GetNumber(const std::string& Name, double& OutValue) const { return Say(Library.view_get_number(Number, Name.c_str(), &OutValue)); }
	FLilyFrameError GetText(const std::string& Name, std::string& OutText) const
	{
		return Read(OutText, [&](char* To, uint32_t Room, uint32_t* Needed) { return Library.view_get_text(Number, Name.c_str(), To, Room, Needed); });
	}

	/**
	 * Calls a function of the page's at its next turn. Arguments: a JSON array, or nothing. Then is called with the answer by Poll,
	 * later; without it a failure is told on the page's console alone. Returns the number of the call, 0 when it is refused.
	 */
	uint32_t Call(const std::string& Name, std::string_view Arguments, FThen Then, FLilyFrameError& OutError)
	{
		uint32_t Asking = 0;
		OutError = Say(Library.view_call(Number, Name.c_str(), Arguments.data(), Length(Arguments), Then ? &Asking : nullptr));
		return Awaits(Asking, std::move(Then));
	}

	/** The same, and waits for the answer. For a page or a script this thread runs. */
	FLilyFrameError CallNow(const std::string& Name, std::string_view Arguments, uint32_t Milliseconds, std::string& OutJson)
	{
		uint32_t Asking = 0;
		if (FLilyFrameError Error = Say(Library.view_call(Number, Name.c_str(), Arguments.data(), Length(Arguments), &Asking)))
		{
			return Error;
		}
		FLilyFrameError Error = Read(OutJson, [&](char* To, uint32_t Room, uint32_t* Needed) {
			return Library.view_result(Number, Asking, Milliseconds, To, Room, Needed);
		});
		if (Error && Error.Status != LFE_CALL_FAILED)
		{
			// (The library keeps an answer until it is taken: this one will be, and dropped.)
			Waiting.emplace(Asking, [](const std::string&, const FLilyFrameError&) {});
		}
		return Error;
	}

	/** Gives the page a function by its name, in place of the one of that name; none takes it back. Otherwise has it then. */
	FLilyFrameError Define(const std::string& Name, FFunction Function)
	{
		if (!Function)
		{
			Functions.erase(Name);
			return {};
		}
		if (Names.count(Name) == 0)
		{
			if (FLilyFrameError Error = bGiven ? Announce(Name) : FLilyFrameError())
			{
				return Error;
			}
			Names.insert(Name);
		}
		Functions[Name] = std::move(Function);
		return {};
	}

	/** The page calls a function that nothing defines. (It never waits for the answer, but of a function taken back.) */
	FFunction Otherwise;

	/** From here on nothing of the program's is called: for an end that has to wait, inside a function that the page called. */
	void Forget()
	{
		Functions.clear();
		Otherwise = nullptr;
		Waiting.clear();
	}

	/** Answers a call by the number of its FLilyFrameReply. */
	FLilyFrameError Answer(uint32_t Ask, const std::string& Json) { return FLilyFrameReply(Host, { {}, {}, Ask, nullptr }).Give(Json); }
	FLilyFrameError AnswerError(uint32_t Ask, const std::string& Why) { return FLilyFrameReply(Host, { {}, {}, Ask, nullptr }).Fail(Why); }

	// ---- Pages of the web. ----

	/**
	 * Binds a site, "https://docs.example.com" ("*." before a name is all that is under it): its pages have the lilyframe object of
	 * an own page for these functions of the program's and these values, names with a space between, and for messages and styles.
	 * Any other site has nothing. The last call for a site counts.
	 */
	FLilyFrameError Allow(const std::string& Origin, const std::string& InFunctions, const std::string& Values)
	{
		const FLilyFrameError Error = Say(Library.view_allow(Number, Origin.c_str(), InFunctions.c_str(), Values.c_str()));
		if (!Error && HasCallsOf(Origin))
		{
			ForgetSite(InFunctions);
		}
		return Error;
	}
	/** Takes all of it back: from here on no function runs for the site, and nothing of it comes. */
	FLilyFrameError Disallow(const std::string& Origin)
	{
		const FLilyFrameError Error = Say(Library.view_allow(Number, Origin.c_str(), nullptr, nullptr));
		if (!Error && HasCallsOf(Origin))
		{
			ForgetSite();
		}
		return Error;
	}

	/**
	 * Runs a script in the page of the web there; Then has its last value, awaited, as Call's has an answer. With an Origin it runs
	 * in no other site's page: LFE_NOTHING is the error.
	 */
	uint32_t RunScript(std::string_view Script, const std::string& Origin, FThen Then, FLilyFrameError& OutError)
	{
		uint32_t Asking = 0;
		const uint32_t Status =
			Library.view_run(Number, Origin.empty() ? nullptr : Origin.c_str(), Script.data(), Length(Script), Then ? &Asking : nullptr);
		OutError = Status == LFE_OK ? FLilyFrameError() : Library.Failed(Status);
		return Awaits(Asking, std::move(Then));
	}

	/** LFE_GO_BACK, _FORWARD, _RELOAD or _STOP. bOutWent is false when there is nowhere to go. */
	FLilyFrameError Go(uint32_t Where, bool& bOutWent)
	{
		const uint32_t Status = Library.view_go(Number, Where);
		bOutWent = Status == LFE_OK;
		return Say(Status);
	}

	/** A MOSS token ("color.accent") or a CSS custom property ("--accent"); an empty value gives it back its own. */
	FLilyFrameError Style(const std::string& Name, const std::string& Value)
	{
		return Say(Library.view_style(Number, Name.c_str(), Value.c_str()));
	}

	/** What a Froglet page shares, in JSON; empty for another page. */
	FLilyFrameError Describe(std::string& OutJson) const
	{
		return Read(OutJson, [&](char* To, uint32_t Room, uint32_t* Needed) { return Library.view_describe(Number, To, Room, Needed); });
	}

	/** JSON for the page's lilyframe.onmessage. */
	FLilyFrameError Post(std::string_view Json) { return Say(Library.view_post(Number, Json.data(), Length(Json))); }

	// ---- Its turns. ----

	/**
	 * The page's turn, for a view without LFE_VIEW_THREADED: on this thread, which is the page's from then on. The program's
	 * functions are called from here. OutNext: in how many seconds it wants the next one; below 0, when OnWake says so.
	 */
	FLilyFrameError Update(double& OutNext) { return Say(Library.view_update(Number, &OutNext)); }

	/** Waits until the page is there (LFE_WAIT_LOADED) or at rest (LFE_WAIT_IDLE). For a page or a script this thread runs. */
	FLilyFrameError Wait(uint32_t What, uint32_t Milliseconds) { return Say(Library.view_wait(Number, What, Milliseconds)); }

	/**
	 * Runs the functions that a page with a thread of its own called: Most of them, for a few milliseconds. True: there are more.
	 * A page that waits often asks many things in a row: the next one is waited for here, not until the next frame.
	 */
	bool Serve(int Most)
	{
		const auto End = std::chrono::steady_clock::now() + std::chrono::milliseconds(4);
		bool bWaits = false;
		std::unique_lock<std::mutex> Lock(Host->Mutex);
		for (int Taken = 0;; ++Taken)
		{
			if (bWaits)
			{
				Host->Changed.wait_until(Lock, End, [this] { return !Host->Calls.empty() || Host->bSpoke; });
			}
			if (Host->Calls.empty() || Taken >= Most || std::chrono::steady_clock::now() >= End)
			{
				return !Host->Calls.empty();
			}
			const FLilyFrameHost::FCall Next = std::move(Host->Calls.front());
			Host->Calls.pop_front();
			bWaits = Next.Held != nullptr;
			Host->bSpoke = false;
			Lock.unlock();
			Run(Next);
			Lock.lock();
		}
	}

	/**
	 * Takes what the page says next; false when it says nothing more. The answers of its functions are given from here, and its calls
	 * of functions that nothing defines are Otherwise's.
	 */
	bool Poll(lfe_event& OutEvent, std::string& OutText)
	{
		OutEvent = {};
		OutEvent.size = sizeof(OutEvent);
		OutText.resize(256);
		uint32_t Status = Library.view_poll(Number, &OutEvent, OutText.data(), Length(OutText));
		if (Status == LFE_BUFFER_TOO_SMALL && OutEvent.text_length < UINT32_MAX)
		{
			OutText.resize(size_t(OutEvent.text_length) + 1);
			Status = Library.view_poll(Number, &OutEvent, OutText.data(), Length(OutText));
		}
		const bool bTaken = Status == LFE_OK && OutEvent.text_length < OutText.size();
		OutText.resize(bTaken ? OutEvent.text_length : 0);
		if (bTaken && OutEvent.kind == LFE_EVENT_RETURN)
		{
			Returned(static_cast<uint32_t>(OutEvent.value));
		}
		else if (bTaken && OutEvent.kind == LFE_EVENT_CALL)
		{
			const auto [Name, Arguments] = Split(OutText);
			Run({ Name, Arguments, static_cast<uint32_t>(OutEvent.value), nullptr });
		}
		else if (bTaken && OutEvent.kind == LFE_EVENT_ADDRESS)
		{
			bSite = !OutText.empty();
			// (An own page that was opened since has them from its first turn.)
			GiveFunctions(!bSite || !bWeb);
		}
		else if (bTaken && OutEvent.kind == LFE_EVENT_DEAD)
		{
			for (const auto& [Asking, Then] : std::exchange(Waiting, {}))
			{
				Then({}, { LFE_PANIC, "the page has ended: " + OutText });
			}
		}
		return bTaken;
	}

	/** The name and the JSON of "health=83", as LFE_EVENT_VALUE says it. */
	static std::pair<std::string, std::string> Split(const std::string& Text)
	{
		const size_t End = std::min(Text.find('='), Text.size());
		return { Text.substr(0, End), End < Text.size() ? Text.substr(End + 1) : std::string() };
	}

	// ---- Its picture. ----

	/** In CSS pixels, with the picture's pixels for each. The size it has already costs nothing. */
	FLilyFrameError Resize(uint32_t InWidth, uint32_t InHeight, float InScale)
	{
		if (InWidth == Width && InHeight == Height && InScale == Scale)
		{
			return {};
		}
		Width = InWidth;
		Height = InHeight;
		Scale = InScale;
		return Say(Library.view_resize(Number, Width, Height, Scale));
	}

	FLilyFrameError Focus(bool bFocused) { return Say(Library.view_focus(Number, bFocused)); }
	FLilyFrameError Visible(bool bVisible) { return Say(Library.view_visible(Number, bVisible)); }
	FLilyFrameError Dark(bool bDark) { return Say(Library.view_color_scheme(Number, bDark ? LFE_SCHEME_DARK : LFE_SCHEME_LIGHT)); }

	/**
	 * The newest picture, if it is newer than number Since; Frame.token is 0 if none is. Its pixels do not change, whatever
	 * the page does, until Library.view_release(Frame.token), from any thread: a renderer reads them where they are.
	 * LFE_TOO_MANY: it has not finished with the last four.
	 */
	FLilyFrameError Acquire(uint64_t Since, lfe_frame& Frame)
	{
		Frame = {};
		Frame.size = sizeof(Frame);
		Frame.kind = LFE_SURFACE_PIXELS;
		Frame.since = Since;
		const uint32_t Status = Library.view_acquire(Number, &Frame);
		if (Status != LFE_OK)
		{
			Frame.token = 0;
			return Say(Status);
		}
		if (!IsSound(Frame))
		{
			Library.view_release(std::exchange(Frame.token, 0));
			return { LFE_PANIC, "the library gave a picture whose rectangles are not in it" };
		}
		return {};
	}

	/** Whether the picture has something at a point: over a scene, the pointer is the page's only there. */
	bool HasSomethingAt(float X, float Y) const
	{
		uint32_t Alpha = 0;
		return Library.view_alpha_at(Number, X, Y, &Alpha) == LFE_OK && Alpha != 0;
	}

	// ---- Input. ----

	FLilyFrameError Pointer(uint32_t Kind, float X, float Y, uint32_t Button, uint32_t Mods)
	{
		return Say(Library.view_pointer(Number, Kind, X, Y, Button, Mods));
	}

	/** Positive DeltaY goes towards the page's end. Unit: LFE_WHEEL_NOTCHES or LFE_WHEEL_PIXELS. */
	FLilyFrameError Wheel(float X, float Y, float DeltaX, float DeltaY, uint32_t Unit, uint32_t Mods)
	{
		return Say(Library.view_wheel(Number, X, Y, DeltaX, DeltaY, Unit, Mods));
	}

	FLilyFrameError Key(uint32_t Action, uint32_t InKey, uint32_t Mods, const char* TextOrNull)
	{
		return Say(Library.view_key(Number, Action, InKey, Mods, TextOrNull));
	}

	FLilyFrameError Text(std::string_view Typed) { return Say(Library.view_text(Number, Typed.data(), Length(Typed))); }

	/** What an input method is composing, and its selection there, in bytes. Empty, it goes away; Text replaces it. */
	FLilyFrameError Compose(std::string_view Composed, uint32_t Begin, uint32_t End)
	{
		return Say(Library.view_compose(Number, Composed.data(), Length(Composed), Begin, End));
	}

	/** The text the next paste takes: given when the user asks to paste, before the key is. */
	FLilyFrameError Clipboard(std::string_view Held) { return Say(Library.view_clipboard(Number, Held.data(), Length(Held))); }

private:
	friend struct FLilyFrameHost;

	FLilyFrameView(const FLilyFrameLibrary& InLibrary, const lfe_view_options& Options, std::function<void()> OnWake)
		: Library(InLibrary)
		, Host(std::make_shared<FLilyFrameHost>(InLibrary, *this, (Options.flags & LFE_VIEW_THREADED) != 0, std::move(OnWake)))
		, Width(Options.width)
		, Height(Options.height)
		, Scale(Options.scale)
	{
	}

	static uint32_t Length(std::string_view Bytes) { return static_cast<uint32_t>(Bytes.size()); }

	FLilyFrameError Say(uint32_t Status) const { return Library.Say(Status); }

	FLilyFrameError Asked(uint32_t Status, bool bAddress = false)
	{
		bAsked = true;
		if (Status == LFE_OK)
		{
			ForgetSite();
			bWeb = bAddress;
		}
		return Say(Status);
	}

	/** Whether calls wait here, of a site that this origin names. (The library knows each spelling of it.) */
	bool HasCallsOf(const std::string& Origin)
	{
		{
			const std::lock_guard<std::mutex> Lock(Host->Mutex);
			if (Host->Calls.empty())
			{
				return false;
			}
		}
		return Library.view_run(Number, Origin.c_str(), "", 0, nullptr) != LFE_NOTHING;
	}

	/**
	 * The library has forgotten what the site said, but for the functions it has Still. Its calls may also wait here: the first ones,
	 * from before its address was taken. They are refused.
	 */
	void ForgetSite(const std::string& Still = {})
	{
		std::vector<uint32_t> Asked;
		if (bWeb || bSite)
		{
			const std::lock_guard<std::mutex> Lock(Host->Mutex);
			std::erase_if(Host->Calls, [&](const FLilyFrameHost::FCall& Call) {
				const bool bGone = !Call.Held && (" " + Still + " ").find(" " + Call.Name + " ") == std::string::npos;
				if (bGone)
				{
					Asked.push_back(Call.Ask);
				}
				return bGone;
			});
		}
		for (const uint32_t Ask : Asked)
		{
			Library.view_answer(Number, Ask, nullptr, 0, "it is not given to this site any more");
		}
	}

	uint32_t Awaits(uint32_t Asking, FThen Then)
	{
		if (Asking != 0)
		{
			Waiting.emplace(Asking, std::move(Then));
		}
		return Asking;
	}

	/**
	 * The library has the program's functions for the program's own pages. A site's calls are events, which Poll takes in order with
	 * its address, and which the library forgets when the site has nothing any more. (Nothing is waited for here: only an own page
	 * stands in a call.)
	 */
	void GiveFunctions(bool bOwn)
	{
		if (std::exchange(bGiven, bOwn) != bOwn)
		{
			for (const std::string& Name : Names)
			{
				Library.view_define(Number, Name.c_str(), bOwn ? &FLilyFrameHost::Called : nullptr, Host.get());
			}
		}
	}

	/** A text the library writes in a buffer. */
	template <class FGive>
	FLilyFrameError Read(std::string& Out, FGive Give) const
	{
		uint32_t Needed = 0;
		Out.resize(1024);
		uint32_t Status = Give(Out.data(), Length(Out), &Needed);
		while (Status == LFE_BUFFER_TOO_SMALL && Needed >= Out.size() && Needed < UINT32_MAX)
		{
			Out.resize(size_t(Needed) + 1);
			Status = Give(Out.data(), Length(Out), &Needed);
		}
		const FLilyFrameError Error = Say(Status);
		Out.resize(Status == LFE_OK && Needed < Out.size() ? Needed : 0);
		return Error;
	}

	/** Tells the library that the program has a function of this name. */
	FLilyFrameError Announce(const std::string& Name)
	{
		if (!Host->bThreaded || !bAsked)
		{
			return Say(Library.view_define(Number, Name.c_str(), &FLilyFrameHost::Called, Host.get()));
		}
		// The library waits here for a function that the page is calling, which may itself wait for this thread. So another thread
		// asks; and when the page stands in such a call, its own thread does, for which the library waits for nothing.
		struct FTold
		{
			bool bDone = false;
			FLilyFrameError Error;
		};
		const auto Told = std::make_shared<FTold>();
		Library.Apart([Told, Name, Kept = Host] {
			FLilyFrameError Error = Kept->Library.Say(Kept->Library.view_define(Kept->Number, Name.c_str(), &FLilyFrameHost::Called, Kept.get()));
			const std::lock_guard<std::mutex> Lock(Kept->Mutex);
			Told->Error = std::move(Error);
			Told->bDone = true;
			Kept->Changed.notify_all();
		});
		std::unique_lock<std::mutex> Lock(Host->Mutex);
		Host->Changed.wait(Lock, [&] { return Told->bDone || Host->bStanding; });
		if (!Told->bDone)
		{
			Host->Names.push_back(Name);
			Host->Changed.notify_all();
			Host->Changed.wait(Lock, [&] { return Host->Names.empty(); });
		}
		return Told->Error;
	}

	/** Runs the function the page called, on this thread. */
	void Run(const FLilyFrameHost::FCall& Call)
	{
		const FLilyFrameReply Reply(Host, Call);
		const auto Found = Functions.find(Call.Name);
		// (A copy: it may define another in its place.)
		if (const FFunction Function = Found == Functions.end() ? Otherwise : Found->second)
		{
#ifdef __cpp_exceptions
			// (Unreal compiles without them, unless a module asks for them.)
			try
			{
				Function(Call.Name, Call.Arguments, Reply);
			}
			catch (const std::exception& Thrown)
			{
				Reply.Fail(Thrown.what());
			}
			catch (...)
			{
				Reply.Fail("the program's function " + Call.Name + " threw");
			}
#else
			Function(Call.Name, Call.Arguments, Reply);
#endif
		}
		else
		{
			Reply.Fail("the program has no function " + Call.Name);
		}
		if (Call.Held)
		{
			// (Refused when it did answer. When it did not, the page may well want no answer: no error is made of it.)
			Reply.Give("null");
		}
	}

	void Returned(uint32_t Asking)
	{
		const auto Found = Waiting.find(Asking);
		if (Found == Waiting.end())
		{
			return;
		}
		const FThen Then = std::move(Found->second);
		Waiting.erase(Found);
		std::string Json;
		const FLilyFrameError Error =
			Read(Json, [&](char* To, uint32_t Room, uint32_t* Needed) { return Library.view_result(Number, Asking, 0, To, Room, Needed); });
		Then(Json, Error);
	}

	static bool IsSound(const lfe_frame& Frame)
	{
		bool bSound = Frame.pixels && Frame.width > 0 && Frame.height > 0 && Frame.stride / 4 >= Frame.width && Frame.scale > 0
			&& Frame.dirty_count >= 1 && Frame.dirty_count <= LFE_MAX_DIRTY;
		for (uint32_t Index = 0; bSound && Index < Frame.dirty_count; ++Index)
		{
			const lfe_rect& Rect = Frame.dirty[Index];
			bSound = Rect.x < Frame.width && Rect.width > 0 && Rect.width <= Frame.width - Rect.x
				&& Rect.y < Frame.height && Rect.height > 0 && Rect.height <= Frame.height - Rect.y;
		}
		return bSound;
	}

	const FLilyFrameLibrary& Library;
	const std::shared_ptr<FLilyFrameHost> Host;
	lfe_view Number = 0;
	bool bAsked = false;
	/** What was opened last is an address. */
	bool bWeb = false;
	/** The address taken last is a site's: its page is there. */
	bool bSite = false;
	bool bGiven = true;

	std::map<std::string, FFunction> Functions;
	/** The functions the library knows of, while bGiven. One taken back stays there: Run finds it gone. */
	std::set<std::string> Names;
	std::map<uint32_t, FThen> Waiting;

	uint32_t Width;
	uint32_t Height;
	float Scale;
};

inline FLilyFrameError FLilyFrameReply::Answer(const std::string& Text, bool bFailed) const
{
	if (!Host || (Ask == 0 && !Held))
	{
		return {};
	}
	if (Held)
	{
		const std::lock_guard<std::mutex> Lock(Host->Mutex);
		if (Held->bDone)
		{
			return { LFE_INVALID_ARGUMENT, "this call has its answer already: the page waited for it, no longer than the function ran" };
		}
		*Held = { true, bFailed, Text };
		Host->Changed.notify_all();
		return {};
	}
	const FLilyFrameLibrary& Library = Host->Library;
	if (bFailed)
	{
		return Library.Say(Library.view_answer(Host->Number, Ask, nullptr, 0, Text.c_str()));
	}
	FLilyFrameError Error = Library.Say(Library.view_answer(Host->Number, Ask, Text.data(), static_cast<uint32_t>(Text.size()), nullptr));
	if (Error.Status == LFE_INVALID_ARGUMENT)
	{
		// (The page still waits when the answer was not JSON.)
		Library.view_answer(Host->Number, Ask, nullptr, 0, Error.Text.c_str());
	}
	return Error;
}

inline void FLilyFrameHost::Called(void* Context, const char* Name, const char* Arguments, uint32_t Length, lfe_reply* Reply) noexcept
{
	FLilyFrameHost& Host = *static_cast<FLilyFrameHost*>(Context);
	FCall Call = { Name ? Name : "", Arguments ? std::string(Arguments, Length) : "[]", 0, nullptr };
	if (Host.Library.reply_later(Reply, &Call.Ask) != LFE_OK)
	{
		// (The page waits, or wants no answer: the library does not say which.)
		Call.Ask = 0;
		Call.Held = std::make_shared<FHeld>();
	}
	const std::shared_ptr<FHeld> Held = Call.Held;

	std::unique_lock<std::mutex> Lock(Host.Mutex);
	if (Host.bClosed || Host.Calls.size() >= MostCalls)
	{
		const char* const Why = Host.bClosed ? "the program has closed this page" : "too many calls wait for the program";
		Lock.unlock();
		if (Held)
		{
			Host.Library.reply_error(Reply, Why);
		}
		else
		{
			Host.Library.view_answer(Host.Number, Call.Ask, nullptr, 0, Why);
		}
		return;
	}
	if (!Host.bThreaded)
	{
		Lock.unlock();
		Host.View.Run(Call);
		Lock.lock();
	}
	else
	{
		Host.Calls.push_back(std::move(Call));
		Host.bStanding = Held != nullptr;
		Host.Changed.notify_all();
		Lock.unlock();
		Host.Ring();
		Lock.lock();
		while (Held)
		{
			if (!Host.Names.empty())
			{
				// (The program's thread waits until they are none: it adds no other.)
				const std::vector<std::string> Defined = Host.Names;
				Lock.unlock();
				for (const std::string& One : Defined)
				{
					Host.Library.view_define(Host.Number, One.c_str(), &Called, &Host);
				}
				Lock.lock();
				Host.Names.clear();
				Host.Changed.notify_all();
			}
			if (Held->bDone || Host.bClosed)
			{
				Host.bStanding = false;
				break;
			}
			Host.Changed.wait(Lock);
		}
	}
	if (Held)
	{
		const FHeld Answer = Held->bDone ? *Held : FHeld{ true, true, "the program has closed this page" };
		Lock.unlock();
		if (Answer.bFailed)
		{
			Host.Library.reply_error(Reply, Answer.Text.c_str());
		}
		else if (Host.Library.reply_json(Reply, Answer.Text.data(), static_cast<uint32_t>(Answer.Text.size())) != LFE_OK)
		{
			Host.Library.reply_error(Reply, Host.Library.Say(LFE_INVALID_ARGUMENT).Text.c_str());
		}
	}
}
