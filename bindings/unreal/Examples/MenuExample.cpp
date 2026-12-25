#include "MenuExample.h"

#include "Blueprint/WidgetTree.h"
#include "LilyFrameWidget.h"
#include "Misc/App.h"

void UMenuExample::NativeOnInitialized()
{
	Super::NativeOnInitialized();
	Menu = WidgetTree->ConstructWidget<ULilyFrameWidget>();
	WidgetTree->RootWidget = Menu;
	Menu->Source = TEXT("Menu/menu.html");
	Menu->bTransparent = true;
	Menu->SetText(TEXT("name"), PlayerName);
	Menu->SetInt(TEXT("volume"), Volume);
	Menu->OnValueChanged.AddDynamic(this, &UMenuExample::OnValueChanged);
	Menu->OnCall.AddDynamic(this, &UMenuExample::OnCall);
}

void UMenuExample::OnValueChanged(const FString& Name, const FString&)
{
	if (Name == TEXT("volume"))
	{
		// (A page of HTML gives what it likes: a volume is made one.)
		Volume = FMath::Clamp(static_cast<int32>(Menu->GetInt(Name)), 0, 100);
		FApp::SetVolumeMultiplier(Volume / 100.0f);
	}
	else if (Name == TEXT("name"))
	{
		PlayerName = Menu->GetText(Name).Left(20);
	}
}

void UMenuExample::OnCall(const FString& Name, const FString&, int32)
{
	if (Name == TEXT("save"))
	{
		SaveConfig();
	}
	if (Name == TEXT("save") || Name == TEXT("quit"))
	{
		RemoveFromParent();
	}
}
