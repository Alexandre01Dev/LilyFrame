#include "LilyFrameWidget.h"

#include "SLilyFrameView.h"
#include "Widgets/Text/STextBlock.h"

#define LOCTEXT_NAMESPACE "LilyFrame"

TSharedPtr<FLilyFramePage> ULilyFrameWidget::GetPage()
{
	if (Page || IsDesignTime() || HasAnyFlags(RF_BeginDestroyed))
	{
		return Page;
	}
	FLilyFramePageOptions Options;
	Options.bTransparent = bTransparent;
	Options.bThreaded = bThreaded;
	Options.bWatch = bWatch;
	Options.Grants = static_cast<uint32>(Grants);
	Page = FLilyFramePage::Make(Options);

	const auto Tell = [this](FOnLilyFrameText& From, FLilyFrameTextEvent& To)
	{
		From.AddWeakLambda(this, [&To](const FString& Text) { To.Broadcast(Text); });
	};
	Tell(Page->OnMessage, OnMessage);
	Tell(Page->OnLoaded, OnLoaded);
	Tell(Page->OnTitleChanged, OnTitleChanged);
	Tell(Page->OnOpenRequested, OnOpenRequested);
	Tell(Page->OnLoadFailed, OnLoadFailed);
	Page->OnValueChanged.AddWeakLambda(this, [this](const FString& Name, const FString& Json) { OnValueChanged.Broadcast(Name, Json); });
	Page->OnCall.AddUObject(this, &ULilyFrameWidget::Called);
	for (const FString& Name : Functions)
	{
		// (BeginDestroy closes the page: nothing of this object is called after.)
		Page->DefineJson(Name, [this, Name](const FString& ArgumentsJson, const FLilyFrameAnswer& Asked) { Called(Name, ArgumentsJson, Asked); });
	}
	Load();
	return Page;
}

void ULilyFrameWidget::Load()
{
	if (!Html.IsEmpty())
	{
		Page->OpenSources({ { TEXT("page.html"), Html } });
	}
	else if (!Source.IsEmpty())
	{
		Page->OpenPage(Source);
	}
}

TSharedRef<SWidget> ULilyFrameWidget::RebuildWidget()
{
	if (!GetPage())
	{
		return SNew(STextBlock).Text(LOCTEXT("InDesigner", "LilyFrame Page"));
	}
	Page->SetVisible(bPageVisible);
	return SNew(SLilyFrameView).Page(Page);
}

void ULilyFrameWidget::ReleaseSlateResources(bool bReleaseChildren)
{
	Super::ReleaseSlateResources(bReleaseChildren);
	// (UMG may build the widget again: the page stays, and rests.)
	if (Page)
	{
		Page->SetVisible(false);
	}
}

void ULilyFrameWidget::BeginDestroy()
{
	if (Page)
	{
		Page->Close();
		Page.Reset();
	}
	Super::BeginDestroy();
}

void ULilyFrameWidget::Called(const FString& Name, const FString& ArgumentsJson, const FLilyFrameAnswer& Asked)
{
	if (!OnCall.IsBound())
	{
		Asked.Fail(TEXT("the widget has no On Call, for ") + Name);
		return;
	}
	const TGuardValue<const FLilyFrameAnswer*> Guard(Waited, Asked.GetNumber() < 0 ? &Asked : nullptr);
	OnCall.Broadcast(Name, ArgumentsJson, Asked.GetNumber());
}

void ULilyFrameWidget::Open(const FString& InSource)
{
	Source = InSource;
	Html.Empty();
	if (Page)
	{
		Load();
	}
	else
	{
		GetPage();
	}
}

bool ULilyFrameWidget::SetInt(const FString& Name, int64 Value)
{
	return GetPage() && Page->SetInt(Name, Value);
}

bool ULilyFrameWidget::SetNumber(const FString& Name, double Value)
{
	return GetPage() && Page->SetNumber(Name, Value);
}

bool ULilyFrameWidget::SetBool(const FString& Name, bool bValue)
{
	return GetPage() && Page->SetBool(Name, bValue);
}

bool ULilyFrameWidget::SetText(const FString& Name, const FString& Value)
{
	return GetPage() && Page->SetText(Name, Value);
}

bool ULilyFrameWidget::SetJson(const FString& Name, const FString& Json)
{
	return GetPage() && Page->SetJson(Name, Json);
}

int64 ULilyFrameWidget::GetInt(const FString& Name)
{
	return GetPage() ? Page->GetInt(Name) : 0;
}

double ULilyFrameWidget::GetNumber(const FString& Name)
{
	return GetPage() ? Page->GetNumber(Name) : 0.0;
}

bool ULilyFrameWidget::GetBool(const FString& Name)
{
	return GetPage() && Page->GetBool(Name);
}

FString ULilyFrameWidget::GetText(const FString& Name)
{
	return GetPage() ? Page->GetText(Name) : FString();
}

FString ULilyFrameWidget::GetJson(const FString& Name)
{
	return GetPage() ? Page->GetJson(Name) : FString();
}

int32 ULilyFrameWidget::Call(const FString& Name, const FString& ArgumentsJson)
{
	const int32 Number = LastCall + 1;
	const auto Told = [this, Number](const FString& Json, const FString& Error) { OnReturn.Broadcast(Number, Json, Error); };
	return GetPage() && Page->CallJson(Name, ArgumentsJson, Told) ? LastCall = Number : 0;
}

bool ULilyFrameWidget::Answer(int32 Ask, const FString& Json)
{
	return Ask < 0 ? Waited && Waited->GiveJson(Json) : GetPage() && Page->Answer(Ask, Json);
}

bool ULilyFrameWidget::AnswerError(int32 Ask, const FString& Why)
{
	return Ask < 0 ? Waited && Waited->Fail(Why) : GetPage() && Page->AnswerError(Ask, Why);
}

bool ULilyFrameWidget::SetStyle(const FString& Name, const FString& Value)
{
	return GetPage() && Page->SetStyle(Name, Value);
}

bool ULilyFrameWidget::Post(const FString& Json)
{
	return GetPage() && Page->Post(Json);
}

void ULilyFrameWidget::SetPageVisible(bool bVisible)
{
	bPageVisible = bVisible;
	if (GetPage())
	{
		Page->SetVisible(bVisible);
	}
}

void ULilyFrameWidget::SetDark(bool bDark)
{
	if (GetPage())
	{
		Page->SetDark(bDark);
	}
}

#if WITH_EDITOR
const FText ULilyFrameWidget::GetPaletteCategory()
{
	return LOCTEXT("Palette", "LilyFrame");
}
#endif

#undef LOCTEXT_NAMESPACE
