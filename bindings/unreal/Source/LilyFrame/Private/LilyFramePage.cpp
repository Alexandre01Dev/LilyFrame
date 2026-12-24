#include "LilyFramePage.h"

#include "LilyFrameInternal.h"
#include "LilyFrameLibrary.h"
#include "Misc/Paths.h"
#include "Policies/CondensedJsonPrintPolicy.h"
#include "Serialization/JsonReader.h"
#include "Serialization/JsonSerializer.h"
#include "Serialization/JsonWriter.h"

using LilyFrame::FromUtf8;
using LilyFrame::Report;
using LilyFrame::ToUtf8;

/** What the page may say, and ask, in one turn; the rest is for the engine's next tick, whatever a page that never stops may do. */
static constexpr int32 MostInATurn = 256;

/** As long as a script may take to be built, and to answer CallNow. */
static constexpr uint32 PatienceInMs = 60000;

/** A path as the library takes it: absolute, from the project's Content folder when it was relative. An address as it is. */
static std::string InContent(const FString& Path)
{
	if (const std::string Address = ToUtf8(Path); FLilyFrameView::IsAddress(Address))
	{
		return Address;
	}
	const FString Content = FPaths::ConvertRelativePathToFull(FPaths::ProjectContentDir());
	return ToUtf8(FPaths::ConvertRelativePathToFull(Content, Path));
}

// (The Json module reads and writes an object or an array: a value alone travels in one.)

FString LilyFrame::ToJson(const TSharedPtr<FJsonValue>& Given)
{
	FString Json;
	const TArray<TSharedPtr<FJsonValue>> Alone = { Given ? Given : MakeShared<FJsonValueNull>() };
	const auto Writer = TJsonWriterFactory<TCHAR, TCondensedJsonPrintPolicy<TCHAR>>::Create(&Json);
	FJsonSerializer::Serialize(Alone, Writer);
	return Json.Mid(1, Json.Len() - 2);
}

TSharedPtr<FJsonValue> LilyFrame::FromJson(const FString& Json)
{
	TArray<TSharedPtr<FJsonValue>> Alone;
	const auto Reader = TJsonReaderFactory<TCHAR>::Create(TEXT("[") + Json + TEXT("]"));
	return FJsonSerializer::Deserialize(Reader, Alone) && Alone.Num() == 1 ? Alone[0] : nullptr;
}

bool FLilyFrameAnswer::Give(const TSharedPtr<FJsonValue>& Value) const
{
	return GiveJson(LilyFrame::ToJson(Value));
}

bool FLilyFrameAnswer::GiveJson(const FString& Json) const
{
	return Report(Reply.Give(ToUtf8(Json)));
}

bool FLilyFrameAnswer::Fail(const FString& Why) const
{
	return Report(Reply.Fail(ToUtf8(Why)));
}

struct FLilyFramePage::FWork
{
	explicit FWork(FLilyFramePage& InPage) : Page(InPage.AsShared())
	{
		++Page->Working;
	}
	~FWork()
	{
		if (--Page->Working == 0 && Page->bOver)
		{
			Page->View.reset();
		}
	}

	/** (What the page calls may make the game let go of it.) */
	const TSharedRef<FLilyFramePage> Page;
};

TSharedRef<FLilyFramePage> FLilyFramePage::Make(const FLilyFramePageOptions& Options)
{
	const TSharedRef<FLilyFramePage> Page = MakeShared<FLilyFramePage>();
	Page->Start(Options, 640, 480);
	return Page;
}

TSharedRef<FLilyFramePage> FLilyFramePage::Open(const FString& Source, const FLilyFramePageOptions& Options)
{
	const TSharedRef<FLilyFramePage> Page = Make(Options);
	Page->OpenPage(Source);
	return Page;
}

TSharedPtr<FLilyFramePage> FLilyFramePage::OpenScript(const FString& Source, FString* OutError)
{
	const TSharedRef<FLilyFramePage> Script = MakeShared<FLilyFramePage>();
	FLilyFramePageOptions Options;
	Options.bThreaded = false;
	Script->Start(Options, 1, 1);
	FString Error = Script->Failure;
	if (Script->View)
	{
		const FWork Work(*Script);
		FLilyFrameError Refused = Script->View->Open(InContent(Source));
		if (!Refused)
		{
			Refused = Script->View->Wait(LFE_WAIT_LOADED, PatienceInMs);
		}
		Error = FromUtf8(Refused.Text);
	}
	if (Error.IsEmpty())
	{
		// (For what it says as it starts.)
		Script->TurnIn(0.0);
		return Script;
	}
	if (OutError)
	{
		*OutError = Error;
	}
	else
	{
		UE_LOG(LogLilyFrame, Error, TEXT("The script does not open: %s"), *Error);
	}
	return nullptr;
}

void FLilyFramePage::Start(const FLilyFramePageOptions& InOptions, uint32 Width, uint32 Height)
{
	Options = InOptions;
	const FLilyFrameLibrary* const Library = LilyFrame::GetLibrary(Failure);
	if (!Library)
	{
		UE_LOG(LogLilyFrame, Error, TEXT("%s"), *Failure);
		return;
	}
	lfe_view_options Given = {};
	Given.flags = (Options.bTransparent ? LFE_VIEW_TRANSPARENT : 0) | (Options.bThreaded ? LFE_VIEW_THREADED : 0);
#if WITH_EDITOR
	Given.flags |= Options.bWatch ? LFE_VIEW_WATCH : 0;
#endif
	Given.width = Width;
	Given.height = Height;
	Given.scale = 1.0f;
	Given.grants = Options.Grants;
	// (The ticker takes a delegate from any thread. A task for the game thread could run in the middle of the world's tick, and
	// what the game does with a call or a message is not for then.)
	const TWeakPtr<FLilyFramePage> Weak = AsShared();
	const auto Wake = [Weak]
	{
		FTSTicker::GetCoreTicker().AddTicker(FTickerDelegate::CreateLambda([Weak](float)
		{
			if (const TSharedPtr<FLilyFramePage> Self = Weak.Pin())
			{
				Self->Turn();
			}
			return false;
		}));
	};
	FLilyFrameError Error;
	View = FLilyFrameView::Create(*Library, Given, Wake, Error);
	if (!Report(Error))
	{
		Failure = FromUtf8(Error.Text);
		return;
	}
	View->Otherwise = [this](const std::string& Name, const std::string& Arguments, const FLilyFrameReply& Reply)
	{
		const FLilyFrameAnswer Answer(Reply);
		if (OnCall.IsBound())
		{
			OnCall.Broadcast(FromUtf8(Name), FromUtf8(Arguments), Answer);
		}
		else
		{
			UE_LOG(LogLilyFrame, Warning, TEXT("The page calls %s, which nothing defines"), *FromUtf8(Name));
			Answer.Fail(TEXT("the game has no function ") + FromUtf8(Name));
		}
	};
}

FLilyFramePage::~FLilyFramePage()
{
	FTSTicker::RemoveTicker(NextTurn);
}

void FLilyFramePage::Close()
{
	FTSTicker::RemoveTicker(NextTurn);
	Failure.Empty();
	Refused.Empty();
	OnValueChanged.Clear();
	OnCall.Clear();
	OnMessage.Clear();
	OnLoaded.Clear();
	OnTitleChanged.Clear();
	OnOpenRequested.Clear();
	OnAddress.Clear();
	OnLoadFailed.Clear();
	bOver = true;
	if (Working == 0)
	{
		View.reset();
	}
	else if (View)
	{
		View->Forget();
	}
}

bool FLilyFramePage::CanOpen()
{
	bDiagnosed = false;
	if (!GetView())
	{
		Refuse(Failure);
	}
	return GetView() != nullptr;
}

bool FLilyFramePage::IsOpening(const FLilyFrameError& Error)
{
	if (!Report(Error))
	{
		Refuse(FromUtf8(Error.Text));
	}
	return !Error;
}

void FLilyFramePage::Refuse(const FString& Why)
{
	Refused = Why;
	TurnIn(0.0);
}

bool FLilyFramePage::OpenPage(const FString& Source)
{
	return CanOpen() && IsOpening(View->Open(InContent(Source)));
}

bool FLilyFramePage::OpenSources(const TArray<TPair<FString, FString>>& Files)
{
	std::vector<std::pair<std::string, std::string>> Texts;
	for (const TPair<FString, FString>& File : Files)
	{
		Texts.emplace_back(ToUtf8(File.Key), ToUtf8(File.Value));
	}
	return CanOpen() && IsOpening(View->OpenSources(Texts));
}

bool FLilyFramePage::OpenFolder(const FString& Folder, const FString& Page)
{
	return CanOpen() && IsOpening(View->LoadFolder(InContent(Folder), ToUtf8(Page)));
}

bool FLilyFramePage::SetInt(const FString& Name, int64 Value)
{
	return GetView() && Report(View->SetInt(ToUtf8(Name), Value));
}

bool FLilyFramePage::SetNumber(const FString& Name, double Value)
{
	return GetView() && Report(View->SetNumber(ToUtf8(Name), Value));
}

bool FLilyFramePage::SetBool(const FString& Name, bool bValue)
{
	return GetView() && Report(View->SetBool(ToUtf8(Name), bValue));
}

bool FLilyFramePage::SetText(const FString& Name, const FString& Value)
{
	return GetView() && Report(View->SetText(ToUtf8(Name), ToUtf8(Value)));
}

bool FLilyFramePage::SetJson(const FString& Name, const FString& Json)
{
	return GetView() && Report(View->Set(ToUtf8(Name), ToUtf8(Json)));
}

bool FLilyFramePage::Set(const FString& Name, const TSharedPtr<FJsonValue>& Value)
{
	return SetJson(Name, LilyFrame::ToJson(Value));
}

bool FLilyFramePage::Set(const FString& Name, const TArray<TSharedPtr<FJsonValue>>& List)
{
	return Set(Name, LilyFrame::Value(List));
}

int64 FLilyFramePage::GetInt(const FString& Name) const
{
	int64_t Value = 0;
	return GetView() && Report(View->GetInt(ToUtf8(Name), Value)) ? Value : 0;
}

double FLilyFramePage::GetNumber(const FString& Name) const
{
	double Value = 0.0;
	return GetView() && Report(View->GetNumber(ToUtf8(Name), Value)) ? Value : 0.0;
}

bool FLilyFramePage::GetBool(const FString& Name) const
{
	return GetInt(Name) != 0;
}

FString FLilyFramePage::GetText(const FString& Name) const
{
	std::string Text;
	return GetView() && Report(View->GetText(ToUtf8(Name), Text)) ? FromUtf8(Text) : FString();
}

FString FLilyFramePage::GetJson(const FString& Name) const
{
	std::string Json;
	return GetView() && Report(View->Get(ToUtf8(Name), Json)) ? FromUtf8(Json) : FString();
}

TSharedPtr<FJsonValue> FLilyFramePage::Get(const FString& Name) const
{
	return LilyFrame::FromJson(GetJson(Name));
}

using FThenJson = TFunction<void(const FString& Json, const FString& Error)>;

/** (None stays none: a failure is then told on the page's console.) */
static FLilyFrameView::FThen InUtf8(FThenJson Then)
{
	if (!Then)
	{
		return nullptr;
	}
	return [Then = MoveTemp(Then)](const std::string& Json, const FLilyFrameError& Error) { Then(FromUtf8(Json), FromUtf8(Error.Text)); };
}

static FThenJson InJson(FLilyFrameThen Then)
{
	if (!Then)
	{
		return nullptr;
	}
	return [Then = MoveTemp(Then)](const FString& Json, const FString& Error) { Then(Error.IsEmpty() ? LilyFrame::FromJson(Json) : nullptr, Error); };
}

bool FLilyFramePage::CallJson(const FString& Name, const FString& ArgumentsJson, FThenJson Then)
{
	FLilyFrameError Error;
	if (GetView())
	{
		View->Call(ToUtf8(Name), ToUtf8(ArgumentsJson), InUtf8(MoveTemp(Then)), Error);
	}
	return GetView() && Report(Error);
}

bool FLilyFramePage::Call(const FString& Name, const TArray<TSharedPtr<FJsonValue>>& Arguments, FLilyFrameThen Then)
{
	return CallJson(Name, LilyFrame::ToJson(LilyFrame::Value(Arguments)), InJson(MoveTemp(Then)));
}

TSharedPtr<FJsonValue> FLilyFramePage::CallNow(const FString& Name, const TArray<TSharedPtr<FJsonValue>>& Arguments, FString* OutError)
{
	FString Error = Options.bThreaded ? TEXT("a page with a thread of its own answers later: Call") : TEXT("the page has ended");
	std::string Json;
	if (GetView() && !Options.bThreaded)
	{
		const FWork Work(*this);
		Error = FromUtf8(View->CallNow(ToUtf8(Name), ToUtf8(LilyFrame::ToJson(LilyFrame::Value(Arguments))), PatienceInMs, Json).Text);
	}
	if (Error.IsEmpty())
	{
		return LilyFrame::FromJson(FromUtf8(Json));
	}
	if (OutError)
	{
		*OutError = Error;
	}
	else
	{
		UE_LOG(LogLilyFrame, Warning, TEXT("%s"), *Error);
	}
	return nullptr;
}

void FLilyFramePage::Define(const FString& Name, FLilyFrameFunction Function)
{
	DefineAsync(Name, [Function = MoveTemp(Function)](const TArray<TSharedPtr<FJsonValue>>& Arguments, const FLilyFrameAnswer& Answer)
	{
		Answer.Give(Function(Arguments));
	});
}

void FLilyFramePage::DefineAsync(const FString& Name, FLilyFrameAsyncFunction Function)
{
	DefineJson(Name, [Function = MoveTemp(Function)](const FString& ArgumentsJson, const FLilyFrameAnswer& Answer)
	{
		const TSharedPtr<FJsonValue> List = LilyFrame::FromJson(ArgumentsJson);
		Function(List ? List->AsArray() : TArray<TSharedPtr<FJsonValue>>(), Answer);
	});
}

void FLilyFramePage::DefineJson(const FString& Name, TFunction<void(const FString& ArgumentsJson, const FLilyFrameAnswer& Answer)> Function)
{
	if (GetView())
	{
		Report(View->Define(ToUtf8(Name), [Function = MoveTemp(Function)](const std::string&, const std::string& Arguments, const FLilyFrameReply& Reply)
		{
			Function(FromUtf8(Arguments), FLilyFrameAnswer(Reply));
		}));
	}
}

void FLilyFramePage::Undefine(const FString& Name)
{
	if (GetView())
	{
		Report(View->Define(ToUtf8(Name), nullptr));
	}
}

bool FLilyFramePage::Answer(int32 Ask, const FString& Json)
{
	return GetView() && Report(View->Answer(static_cast<uint32>(Ask), ToUtf8(Json)));
}

bool FLilyFramePage::AnswerError(int32 Ask, const FString& Why)
{
	return GetView() && Report(View->AnswerError(static_cast<uint32>(Ask), ToUtf8(Why)));
}

/** With a space between. (So one that has a space would be two.) */
static std::string InNames(const TArray<FString>& Names, FLilyFrameError& OutError)
{
	std::string All;
	for (const FString& Given : Names)
	{
		const std::string Name = ToUtf8(Given);
		if (Name.empty() || Name.find_first_of(" \t\n\f\r") != std::string::npos)
		{
			OutError = { LFE_INVALID_ARGUMENT, "\"" + Name + "\" is not the name of a function or a value: one text for each" };
		}
		All += (All.empty() ? "" : " ") + Name;
	}
	return All;
}

bool FLilyFramePage::Allow(const FString& Origin, const TArray<FString>& Functions, const TArray<FString>& Values)
{
	FLilyFrameError Error;
	const std::string Called = InNames(Functions, Error), Given = InNames(Values, Error);
	return GetView() && Report(Error) && Report(View->Allow(ToUtf8(Origin), Called, Given));
}

bool FLilyFramePage::Disallow(const FString& Origin)
{
	return GetView() && Report(View->Disallow(ToUtf8(Origin)));
}

bool FLilyFramePage::RunJson(const FString& Script, const FString& Origin, FThenJson Then)
{
	FLilyFrameError Error;
	if (GetView())
	{
		View->RunScript(ToUtf8(Script), ToUtf8(Origin), InUtf8(MoveTemp(Then)), Error);
	}
	return GetView() && Report(Error);
}

bool FLilyFramePage::Run(const FString& Script, const FString& Origin, FLilyFrameThen Then)
{
	return RunJson(Script, Origin, InJson(MoveTemp(Then)));
}

bool FLilyFramePage::Go(uint32 Where)
{
	bool bWent = false;
	return GetView() && Report(View->Go(Where, bWent)) && bWent;
}

bool FLilyFramePage::SetStyle(const FString& Name, const FString& Value)
{
	return GetView() && Report(View->Style(ToUtf8(Name), ToUtf8(Value)));
}

FString FLilyFramePage::Describe() const
{
	std::string Json;
	return GetView() && Report(View->Describe(Json)) ? FromUtf8(Json) : FString();
}

bool FLilyFramePage::Post(const FString& Json)
{
	return GetView() && Report(View->Post(ToUtf8(Json)));
}

void FLilyFramePage::SetVisible(bool bVisible)
{
	if (GetView())
	{
		Report(View->Visible(bVisible));
	}
}

void FLilyFramePage::SetDark(bool bDark)
{
	if (GetView())
	{
		Report(View->Dark(bDark));
	}
}

void FLilyFramePage::TurnIn(double Seconds)
{
	FTSTicker::RemoveTicker(NextTurn);
	NextTurn = FTSTicker::GetCoreTicker().AddTicker(FTickerDelegate::CreateSP(this, &FLilyFramePage::OnTime), static_cast<float>(Seconds));
}

bool FLilyFramePage::OnTime(float)
{
	Turn();
	return false; // Once.
}

void FLilyFramePage::Turn()
{
	FTSTicker::RemoveTicker(NextTurn);
	const FWork Work(*this);
	if (!Refused.IsEmpty())
	{
		const FString Why = MoveTemp(Refused);
		Refused.Empty();
		OnLoadFailed.Broadcast(Why);
	}
	if (!GetView())
	{
		return;
	}

	double Next = -1.0;
	if (Options.bThreaded)
	{
		Next = View->Serve(MostInATurn) ? 0.0 : -1.0;
	}
	else
	{
		Report(View->Update(Next));
	}
	lfe_event Event;
	std::string Text;
	int32 Taken = 0;
	while (!bOver && Taken < MostInATurn && View->Poll(Event, Text))
	{
		++Taken;
		Hear(Event, FromUtf8(Text));
	}
	if (bOver)
	{
		return;
	}
	if (Taken == MostInATurn)
	{
		Next = 0.0;
	}
	if (Next >= 0.0)
	{
		TurnIn(Next);
	}
	OnTurn.Broadcast();
}

void FLilyFramePage::Hear(const lfe_event& Event, const FString& Text)
{
	OnEvent.Broadcast(Event, Text);
	switch (Event.kind)
	{
	case LFE_EVENT_VALUE:
	{
		FString Name, Json;
		Text.Split(TEXT("="), &Name, &Json);
		OnValueChanged.Broadcast(Name, Json);
		break;
	}
	case LFE_EVENT_LOADED:
		bDiagnosed = false;
		OnLoaded.Broadcast(Text);
		break;
	case LFE_EVENT_ADDRESS:
		Address = Text;
		bCanGoBack = (Event.value & 1) != 0;
		bCanGoForward = (Event.value & 2) != 0;
		OnAddress.Broadcast(Address);
		break;
	case LFE_EVENT_LOAD_FAILED:
		if (!bDiagnosed)
		{
			UE_LOG(LogLilyFrame, Error, TEXT("The page cannot be shown: %s"), *Text);
		}
		OnLoadFailed.Broadcast(Text);
		break;
	case LFE_EVENT_DIAGNOSTIC:
		Diagnose(Text);
		break;
	case LFE_EVENT_TITLE:
		OnTitleChanged.Broadcast(Text);
		break;
	case LFE_EVENT_MESSAGE:
		OnMessage.Broadcast(Text);
		break;
	case LFE_EVENT_OPEN:
		OnOpenRequested.Broadcast(Text);
		break;
	case LFE_EVENT_CONSOLE:
	{
		// (A page writes as much as it likes; the game's log keeps the start.)
		const FString Line = Text.Left(1000);
		if (Event.value > 0)
		{
			UE_LOG(LogLilyFrame, Warning, TEXT("The page's console: %s"), *Line);
		}
		else
		{
			UE_LOG(LogLilyFrame, Log, TEXT("The page's console: %s"), *Line);
		}
		break;
	}
	case LFE_EVENT_DEAD:
		UE_LOG(LogLilyFrame, Error, TEXT("The page has ended: %s"), *Text);
		Failure = Text;
		bOver = true;
		OnLoadFailed.Broadcast(Text);
		break;
	default:
		break;
	}
}

void FLilyFramePage::Diagnose(const FString& Json)
{
	const TSharedPtr<FJsonValue> Value = LilyFrame::FromJson(Json);
	const TSharedPtr<FJsonObject>* Mistake = nullptr;
	if (!Value || !Value->TryGetObject(Mistake))
	{
		return;
	}
	const auto Said = [Mistake](const TCHAR* Name)
	{
		FString Text;
		(*Mistake)->TryGetStringField(Name, Text);
		return Text;
	};
	int32 Line = 0, Column = 0;
	(*Mistake)->TryGetNumberField(TEXT("line"), Line);
	(*Mistake)->TryGetNumberField(TEXT("column"), Column);
	const FString Help = Said(TEXT("help"));
	const FString Text = FString::Printf(TEXT("%s:%d:%d: %s %s%s%s"), *Said(TEXT("file")), Line, Column, *Said(TEXT("code")), *Said(TEXT("message")),
		Help.IsEmpty() ? TEXT("") : TEXT("\n  "), *Help);
	if (Said(TEXT("severity")) == TEXT("error"))
	{
		bDiagnosed = true;
		UE_LOG(LogLilyFrame, Error, TEXT("%s"), *Text);
	}
	else
	{
		UE_LOG(LogLilyFrame, Warning, TEXT("%s"), *Text);
	}
}
