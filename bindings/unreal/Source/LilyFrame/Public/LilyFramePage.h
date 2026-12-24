#pragma once

#include "CoreMinimal.h"
#include "Containers/Ticker.h"
#include "LilyFrameJson.h"
#include "LilyFrameView.h"
#include "Templates/Function.h"

/** What a page is made with. */
struct FLilyFramePageOptions
{
	/** What the page does not paint shows what is behind it, and lets the mouse through. */
	bool bTransparent = false;
	/** A thread of the library's runs the page, and no frame of the game waits for it; else the game thread runs it. */
	bool bThreaded = true;
	/** In the editor, a file of the page's that is saved loads it again, with its values. A packaged game never does. */
	bool bWatch = true;
	/** What the page may reach beyond its own folder, as LFE_GRANT_* bits. */
	uint32 Grants = 0;
};

/** How a function of the game's answers the page: once, now or later, from any thread. A copy answers the same call. */
class LILYFRAME_API FLilyFrameAnswer
{
public:
	explicit FLilyFrameAnswer(const FLilyFrameReply& InReply) : Reply(InReply) {}

	/** Null is no value: JSON's null. */
	bool Give(const TSharedPtr<FJsonValue>& Value) const;
	bool GiveJson(const FString& Json) const;
	/** An error, thrown where the page called. */
	bool Fail(const FString& Why) const;

	/** What FLilyFramePage::Answer takes in place of this; 0: the page wants no answer; -1: it waits, the function answers now. */
	int32 GetNumber() const { return Reply.GetNumber(); }

private:
	FLilyFrameReply Reply;
};

/** A function of the game's that a page calls: null for one that answers nothing. */
using FLilyFrameFunction = TFunction<TSharedPtr<FJsonValue>(const TArray<TSharedPtr<FJsonValue>>& Arguments)>;
/** One that answers later, or fails. A page in Froglet that waits for the answer gets it before the function returns. */
using FLilyFrameAsyncFunction = TFunction<void(const TArray<TSharedPtr<FJsonValue>>& Arguments, const FLilyFrameAnswer& Answer)>;
/** The answer of a function of the page's; null when it failed, and Error says why. */
using FLilyFrameThen = TFunction<void(const TSharedPtr<FJsonValue>& Answer, const FString& Error)>;

DECLARE_MULTICAST_DELEGATE_OneParam(FOnLilyFrameText, const FString& /* Text */);
DECLARE_MULTICAST_DELEGATE_TwoParams(FOnLilyFrameValue, const FString& /* Name */, const FString& /* Json */);
DECLARE_MULTICAST_DELEGATE_ThreeParams(
	FOnLilyFrameCall, const FString& /* Name */, const FString& /* ArgumentsJson */, const FLilyFrameAnswer& /* Answer */);
DECLARE_MULTICAST_DELEGATE_TwoParams(FOnLilyFrameEvent, const lfe_event& /* Event */, const FString& /* Text */);

/**
 * A page of LilyFrame's, or a script in Froglet, bound to the game: its values, its functions, the game's. An SLilyFrameView
 * shows it. All of it is for the game thread, and the game's functions and events come there, whatever thread runs the page. A
 * path is relative to the project's Content folder, or absolute. A call that is refused returns false, and the log says why.
 *
 * Or a page of the web, by its address (https://example.com): it has nothing of the game's but what Allow gives its site.
 */
class LILYFRAME_API FLilyFramePage : public TSharedFromThis<FLilyFramePage>
{
public:
	/** A page of the game's own: a .fletx, an .html, or a folder; or an address. It loads on; OnLoaded or OnLoadFailed is told at a later tick. */
	static TSharedRef<FLilyFramePage> Open(const FString& Source, const FLilyFramePageOptions& Options = {});
	/** The same without a page yet. */
	static TSharedRef<FLilyFramePage> Make(const FLilyFramePageOptions& Options = {});
	/** A script in Froglet (.flet), which has no picture: it is there on return, for CallNow. Null when it does not open. */
	static TSharedPtr<FLilyFramePage> OpenScript(const FString& Source, FString* OutError = nullptr);

	~FLilyFramePage();
	/** Ends the page: from then on nothing of the game's is called. For an owner that goes before the page's last reference. */
	void Close();

	/** Another page in place of this one. What Define gave stays, and values set before the first page. */
	bool OpenPage(const FString& Source);
	/** The same from texts, a name and a text each, the page first: { { TEXT("page.html"), Html } }. */
	bool OpenSources(const TArray<TPair<FString, FString>>& Files);
	/** Any page, trusted or not: it reads this folder and no Froglet program of it runs. */
	bool OpenFolder(const FString& Folder, const FString& Page = TEXT("index.html"));

	/** A value of the page's. A Froglet page refuses a wrong name or type, and the log names the nearest one. */
	bool SetInt(const FString& Name, int64 Value);
	bool SetNumber(const FString& Name, double Value);
	bool SetBool(const FString& Name, bool bValue);
	bool SetText(const FString& Name, const FString& Value);
	bool SetJson(const FString& Name, const FString& Json);
	bool Set(const FString& Name, const TSharedPtr<FJsonValue>& Value);
	bool Set(const FString& Name, const TArray<TSharedPtr<FJsonValue>>& List);

	/** The last value, the game's or the page's; 0, false or empty before the page has started. */
	int64 GetInt(const FString& Name) const;
	double GetNumber(const FString& Name) const;
	bool GetBool(const FString& Name) const;
	FString GetText(const FString& Name) const;
	FString GetJson(const FString& Name) const;
	TSharedPtr<FJsonValue> Get(const FString& Name) const;

	/** Calls a function of the page's at its next turn. Then has its answer, at a later tick; without it a failure is logged. */
	bool Call(const FString& Name, const TArray<TSharedPtr<FJsonValue>>& Arguments = {}, FLilyFrameThen Then = nullptr);
	bool CallJson(const FString& Name, const FString& ArgumentsJson, TFunction<void(const FString& Json, const FString& Error)> Then = nullptr);
	/** The same, and waits for the answer: for a script, or a page the game thread runs. Null when it failed. */
	TSharedPtr<FJsonValue> CallNow(const FString& Name, const TArray<TSharedPtr<FJsonValue>>& Arguments = {}, FString* OutError = nullptr);

	/** Gives the page a function by its name, in place of the one of that name. It is called until Undefine, or the page's end. */
	void Define(const FString& Name, FLilyFrameFunction Function);
	void DefineAsync(const FString& Name, FLilyFrameAsyncFunction Function);
	void DefineJson(const FString& Name, TFunction<void(const FString& ArgumentsJson, const FLilyFrameAnswer& Answer)> Function);
	void Undefine(const FString& Name);
	/** Answers a call by its FLilyFrameAnswer's number. */
	bool Answer(int32 Ask, const FString& Json);
	bool AnswerError(int32 Ask, const FString& Why);

	/**
	 * Binds a site, "https://docs.example.com" ("*." before a name is all that is under it): its pages have the lilyframe object of an
	 * own page for these functions (Define's, or OnCall's) and these values (Set's), and for messages and styles. Any other site has
	 * nothing. The last call for a site counts. Any script the site loads speaks for it: give it small functions, and check what they
	 * are given. What it writes in a value is read by Get while its page is there: what counts stays in the game.
	 */
	bool Allow(const FString& Origin, const TArray<FString>& Functions = {}, const TArray<FString>& Values = {});
	/** Takes all of it back: from here on no function runs for the site, and nothing of it comes. */
	bool Disallow(const FString& Origin);
	/**
	 * Runs a script in the page of the web there: Then has its last value, awaited, at a later tick. It needs no Allow. With an Origin it
	 * is refused in another site's page. The page can read the script.
	 */
	bool Run(const FString& Script, const FString& Origin = FString(), FLilyFrameThen Then = nullptr);
	bool RunJson(const FString& Script, const FString& Origin, TFunction<void(const FString& Json, const FString& Error)> Then = nullptr);
	/** For pages of the web. False when there is nowhere to go. */
	bool GoBack() { return Go(LFE_GO_BACK); }
	bool GoForward() { return Go(LFE_GO_FORWARD); }
	bool Reload() { return Go(LFE_GO_RELOAD); }
	/** The page on its way is given up, and the one there stays. */
	bool Stop() { return Go(LFE_GO_STOP); }

	/** A MOSS token ("color.accent") or a CSS custom property ("--accent"); an empty value gives it back its own. */
	bool SetStyle(const FString& Name, const FString& Value);
	/** What a Froglet page shares, in JSON: its values, its functions, their types; empty for another page. */
	FString Describe() const;
	/** JSON for the page's lilyframe.onmessage. */
	bool Post(const FString& Json);
	/** Not visible, a page draws nothing and its animations wait. */
	void SetVisible(bool bVisible);
	/** What the page's prefers-color-scheme sees. */
	void SetDark(bool bDark);

	/** The page changed one of its values. */
	FOnLilyFrameValue OnValueChanged;
	/** The page called a function that Define did not give. */
	FOnLilyFrameCall OnCall;
	/** The JSON the page posted (lilyframe.postMessage). */
	FOnLilyFrameText OnMessage;
	/** The page is there; its title. In the editor, again after each change. */
	FOnLilyFrameText OnLoaded;
	/** Another title than the one OnLoaded told. */
	FOnLilyFrameText OnTitleChanged;
	/** A web or mail address the user asked to open: the game decides. */
	FOnLilyFrameText OnOpenRequested;
	/** GetAddress, CanGoBack or CanGoForward has changed. The user is to see whose page it is; what the game says goes to it now. */
	FOnLilyFrameText OnAddress;
	/** Why there is no page: it cannot be read or built, the native library is missing, or a fault ended it. */
	FOnLilyFrameText OnLoadFailed;

	/** The address of the page of the web in the picture; empty for a page of the game's own. */
	const FString& GetAddress() const { return Address; }
	/** Whether GoBack and GoForward lead somewhere. */
	bool CanGoBack() const { return bCanGoBack; }
	bool CanGoForward() const { return bCanGoForward; }

	/** For the widget that shows it: the view, null when there is none; all that it says; the end of each of its turns. */
	FLilyFrameView* GetView() const { return bOver ? nullptr : View.get(); }
	const FLilyFramePageOptions& GetOptions() const { return Options; }
	FOnLilyFrameEvent OnEvent;
	FSimpleMulticastDelegate OnTurn;
	/** Another turn, at the engine's first tick after this time. */
	void TurnIn(double Seconds);

private:
	/** The view is at work up the stack: it is let go only after that. */
	struct FWork;

	/** (Not a constructor: TSharedFromThis wants the page in a TSharedRef first.) */
	void Start(const FLilyFramePageOptions& InOptions, uint32 Width, uint32 Height);
	/** Whether there is a view to open a page in, and whether that page is on its way. When not, Refuse has the reason. */
	bool CanOpen();
	bool IsOpening(const FLilyFrameError& Error);
	/** Tells OnLoadFailed at the next tick, as for a page that is there and cannot be shown. */
	void Refuse(const FString& Why);
	/** What the page did since the last time: its turn when it runs here, the functions it called, what it says. */
	void Turn();
	bool OnTime(float DeltaTime);
	void Hear(const lfe_event& Event, const FString& Text);
	bool Go(uint32 Where);
	/** A mistake in the page's files, in the log. */
	void Diagnose(const FString& Json);

	std::unique_ptr<FLilyFrameView> View;
	FLilyFramePageOptions Options;
	/** Why there is no view, and why the page asked for is not opened. */
	FString Failure;
	FString Refused;
	FString Address;
	FTSTicker::FDelegateHandle NextTurn;
	int32 Working = 0;
	bool bOver = false;
	/** The mistakes of the page being opened are in the log already. */
	bool bDiagnosed = false;
	bool bCanGoBack = false;
	bool bCanGoForward = false;
};
