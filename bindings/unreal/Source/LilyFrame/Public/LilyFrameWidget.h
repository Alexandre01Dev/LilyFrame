#pragma once

#include "CoreMinimal.h"
#include "Components/Widget.h"
#include "LilyFramePage.h"
#include "LilyFrameWidget.generated.h"

class SLilyFrameView;

DECLARE_DYNAMIC_MULTICAST_DELEGATE_OneParam(FLilyFrameTextEvent, const FString&, Text);
DECLARE_DYNAMIC_MULTICAST_DELEGATE_TwoParams(FLilyFrameValueEvent, const FString&, Name, const FString&, Json);
DECLARE_DYNAMIC_MULTICAST_DELEGATE_ThreeParams(FLilyFrameCallEvent, const FString&, Name, const FString&, ArgumentsJson, int32, Ask);
DECLARE_DYNAMIC_MULTICAST_DELEGATE_ThreeParams(FLilyFrameReturnEvent, int32, Call, const FString&, Json, const FString&, Error);

/** What a page may reach beyond its own folder: the native library's LFE_GRANT_*. */
UENUM(meta = (Bitflags, UseEnumValuesAsMaskValuesInEditor = "true"))
enum class ELilyFrameGrants : uint8
{
	None = 0 UMETA(Hidden),
	/** The web: pictures, fonts, styles, fetch, sockets. */
	Network = 1,
	/** Its scripts write the clipboard, during a gesture of the user's. */
	ClipboardWrite = 2,
	/** What it stores stays, in the project's Saved/LilyFrame. */
	Storage = 4,
	/** Its Froglet logic runs as native code, with the game's own powers: only for pages that ship with the game. */
	NativeLogic = 8
};

/** A site of the web, and what its pages have of the game's. Any other site has nothing. */
USTRUCT(BlueprintType)
struct FLilyFrameSite
{
	GENERATED_BODY()

	/** "https://docs.example.com". With "*." before a name, all that is under it. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "LilyFrame")
	FString Origin;

	/** The functions its pages may call: On Call tells them. Any script the site loads speaks for it: check what they are given. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "LilyFrame")
	TArray<FString> Functions;

	/** The values its pages are given, and may write. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "LilyFrame")
	TArray<FString> Values;
};

/**
 * A page in UMG, in Froglet or in HTML, for the designer and for Blueprints; C++ has all of it in GetPage. It loads as it is first
 * used or shown, and ends with this object: hidden, or built again by UMG, it keeps its values.
 */
UCLASS(meta = (DisplayName = "LilyFrame Page"))
class LILYFRAME_API ULilyFrameWidget : public UWidget
{
	GENERATED_BODY()

public:
	/** A .fletx, an .html or a folder: relative to the project's Content folder, or absolute. Or an address, https://example.com. */
	UPROPERTY(EditAnywhere, BlueprintReadOnly, Category = "LilyFrame")
	FString Source;

	/** A page given as text, in place of Source. */
	UPROPERTY(EditAnywhere, BlueprintReadOnly, Category = "LilyFrame", meta = (MultiLine = "true"))
	FString Html;

	/**
	 * The functions of the game's whose answer a page in Froglet waits for, as in `extern "app" fun price(item: String): Int`:
	 * On Call tells them like the others, and answers them before it ends.
	 */
	UPROPERTY(EditAnywhere, BlueprintReadOnly, Category = "LilyFrame")
	TArray<FString> Functions;

	/** For a page of the web: the sites that have something of the game's from the start. Allow and Disallow are for later. */
	UPROPERTY(EditAnywhere, BlueprintReadOnly, Category = "LilyFrame", meta = (TitleProperty = "Origin"))
	TArray<FLilyFrameSite> Sites;

	/** What the page does not paint shows what is behind it, and lets the mouse through. */
	UPROPERTY(EditAnywhere, BlueprintReadOnly, Category = "LilyFrame")
	bool bTransparent = false;

	/** In the editor, a file of the page's that is saved loads it again, with its values. */
	UPROPERTY(EditAnywhere, BlueprintReadOnly, Category = "LilyFrame", AdvancedDisplay)
	bool bWatch = true;

	/** A thread of its own runs the page, and no frame of the game waits for it; else the game thread runs it. */
	UPROPERTY(EditAnywhere, BlueprintReadOnly, Category = "LilyFrame", AdvancedDisplay)
	bool bThreaded = true;

	UPROPERTY(EditAnywhere, BlueprintReadOnly, Category = "LilyFrame", AdvancedDisplay,
		meta = (Bitmask, BitmaskEnum = "/Script/LilyFrame.ELilyFrameGrants"))
	int32 Grants = 0;

	/** The address of the page of the web in the picture, for the user to see whose it is; empty for a page of the game's own. */
	UPROPERTY(BlueprintReadOnly, Transient, Category = "LilyFrame")
	FString Address;

	/** Whether Go Back and Go Forward lead somewhere, for the buttons that call them. */
	UPROPERTY(BlueprintReadOnly, Transient, Category = "LilyFrame")
	bool bCanGoBack = false;
	UPROPERTY(BlueprintReadOnly, Transient, Category = "LilyFrame")
	bool bCanGoForward = false;

	/** The page changed one of its values. */
	UPROPERTY(BlueprintAssignable, Category = "LilyFrame")
	FLilyFrameValueEvent OnValueChanged;

	/** The page calls a function of the game's: its arguments are a JSON array, and Ask is for Answer (0: it wants none). */
	UPROPERTY(BlueprintAssignable, Category = "LilyFrame")
	FLilyFrameCallEvent OnCall;

	/** The answer to Call or Run, by the number it gave, or why there is none. */
	UPROPERTY(BlueprintAssignable, Category = "LilyFrame")
	FLilyFrameReturnEvent OnReturn;

	/** The JSON the page posted (lilyframe.postMessage). */
	UPROPERTY(BlueprintAssignable, Category = "LilyFrame")
	FLilyFrameTextEvent OnMessage;

	/** The page is there; its title. */
	UPROPERTY(BlueprintAssignable, Category = "LilyFrame")
	FLilyFrameTextEvent OnLoaded;

	/** Another title than the one On Loaded told. */
	UPROPERTY(BlueprintAssignable, Category = "LilyFrame")
	FLilyFrameTextEvent OnTitleChanged;

	/** A web or mail address the user asked to open: nothing opens it but the game. */
	UPROPERTY(BlueprintAssignable, Category = "LilyFrame")
	FLilyFrameTextEvent OnOpenRequested;

	/** Address, Can Go Back or Can Go Forward has changed. */
	UPROPERTY(BlueprintAssignable, Category = "LilyFrame")
	FLilyFrameTextEvent OnAddress;

	/** Why there is no page. */
	UPROPERTY(BlueprintAssignable, Category = "LilyFrame")
	FLilyFrameTextEvent OnLoadFailed;

	/** Another page in place of this one. */
	UFUNCTION(BlueprintCallable, Category = "LilyFrame")
	void Open(const FString& InSource);

	/** A value of the page's. False when it refuses the name or the type: the log says why. */
	UFUNCTION(BlueprintCallable, Category = "LilyFrame")
	bool SetInt(const FString& Name, int64 Value);
	UFUNCTION(BlueprintCallable, Category = "LilyFrame")
	bool SetNumber(const FString& Name, double Value);
	UFUNCTION(BlueprintCallable, Category = "LilyFrame")
	bool SetBool(const FString& Name, bool bValue);
	UFUNCTION(BlueprintCallable, Category = "LilyFrame")
	bool SetText(const FString& Name, const FString& Value);
	UFUNCTION(BlueprintCallable, Category = "LilyFrame")
	bool SetJson(const FString& Name, const FString& Json);

	/** The last value, the game's or the page's; 0, false or empty before the page has started. */
	UFUNCTION(BlueprintCallable, Category = "LilyFrame")
	int64 GetInt(const FString& Name);
	UFUNCTION(BlueprintCallable, Category = "LilyFrame")
	double GetNumber(const FString& Name);
	UFUNCTION(BlueprintCallable, Category = "LilyFrame")
	bool GetBool(const FString& Name);
	UFUNCTION(BlueprintCallable, Category = "LilyFrame")
	FString GetText(const FString& Name);
	UFUNCTION(BlueprintCallable, Category = "LilyFrame")
	FString GetJson(const FString& Name);

	/** Calls a function of the page's: On Return has the answer, later, with this number (0: refused, the log says why). */
	UFUNCTION(BlueprintCallable, Category = "LilyFrame")
	int32 Call(const FString& Name, const FString& ArgumentsJson = TEXT("[]"));

	/** Answers the On Call that gave this Ask. */
	UFUNCTION(BlueprintCallable, Category = "LilyFrame")
	bool Answer(int32 Ask, const FString& Json);
	/** The same with an error, thrown where the page called. */
	UFUNCTION(BlueprintCallable, Category = "LilyFrame")
	bool AnswerError(int32 Ask, const FString& Why);

	/** Binds a site to the game, as Sites does: the last call for one counts. False when it is refused: the log says why. */
	UFUNCTION(BlueprintCallable, Category = "LilyFrame", meta = (AutoCreateRefTerm = "InFunctions, Values"))
	bool Allow(const FString& Origin, const TArray<FString>& InFunctions, const TArray<FString>& Values);
	/** Takes all of it back: nothing of the site comes any more. */
	UFUNCTION(BlueprintCallable, Category = "LilyFrame")
	bool Disallow(const FString& Origin);
	/** Runs a script in the page of the web there: On Return has its last value. With an Origin, in a page of that site alone. */
	UFUNCTION(BlueprintCallable, Category = "LilyFrame")
	int32 Run(const FString& Script, const FString& Origin);
	/** For pages of the web. False when there is nowhere to go. */
	UFUNCTION(BlueprintCallable, Category = "LilyFrame")
	bool GoBack();
	UFUNCTION(BlueprintCallable, Category = "LilyFrame")
	bool GoForward();
	UFUNCTION(BlueprintCallable, Category = "LilyFrame")
	bool Reload();
	/** The page on its way is given up, and the one there stays. */
	UFUNCTION(BlueprintCallable, Category = "LilyFrame")
	bool Stop();

	/** A MOSS token ("color.accent") or a CSS custom property ("--accent"); an empty value gives it back its own. */
	UFUNCTION(BlueprintCallable, Category = "LilyFrame")
	bool SetStyle(const FString& Name, const FString& Value);

	/** JSON for the page's lilyframe.onmessage. */
	UFUNCTION(BlueprintCallable, Category = "LilyFrame")
	bool Post(const FString& Json);

	/** Not visible, a page draws nothing and its animations wait. */
	UFUNCTION(BlueprintCallable, Category = "LilyFrame")
	void SetPageVisible(bool bVisible);

	/** What the page's prefers-color-scheme sees. */
	UFUNCTION(BlueprintCallable, Category = "LilyFrame")
	void SetDark(bool bDark);

	/** The page itself, for C++. Null in the designer, where no page runs. */
	TSharedPtr<FLilyFramePage> GetPage();

	virtual void ReleaseSlateResources(bool bReleaseChildren) override;
	virtual void BeginDestroy() override;
#if WITH_EDITOR
	virtual const FText GetPaletteCategory() override;
#endif

protected:
	virtual TSharedRef<SWidget> RebuildWidget() override;

private:
	void Load();
	void Called(const FString& Name, const FString& ArgumentsJson, const FLilyFrameAnswer& Asked);

	TSharedPtr<FLilyFramePage> Page;
	/** The call On Call is telling, when the page waits for its answer. */
	const FLilyFrameAnswer* Waited = nullptr;
	int32 LastCall = 0;
	/** What tells On Return the answer to the next number. */
	TFunction<void(const FString& Json, const FString& Error)> Return();
	bool bPageVisible = true;
};
