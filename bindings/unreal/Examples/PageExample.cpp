#include "PageExample.h"

#include "Engine/GameViewportClient.h"
#include "Engine/World.h"
#include "GameFramework/PlayerController.h"
#include "SLilyFrameView.h"

void APageExample::BeginPlay()
{
	Super::BeginPlay();
	Page = FLilyFramePage::Make();
	Page->OnMessage.AddUObject(this, &APageExample::OnMessage);
	Page->OpenFolder(TEXT("Page"));
	Page->Post(TEXT("{\"host\": \"Unreal Engine\"}"));

	Widget = SNew(SLilyFrameView).Page(Page);
	GetWorld()->GetGameViewport()->AddViewportWidgetContent(Widget.ToSharedRef());
	PlayerOwner->SetInputMode(FInputModeGameAndUI());
	PlayerOwner->SetShowMouseCursor(true);
}

void APageExample::EndPlay(const EEndPlayReason::Type Reason)
{
	if (UGameViewportClient* const Viewport = GetWorld()->GetGameViewport(); Viewport && Widget)
	{
		Viewport->RemoveViewportWidgetContent(Widget.ToSharedRef());
	}
	Page.Reset();
	Super::EndPlay(Reason);
}

void APageExample::OnMessage(const FString& Json)
{
	UE_LOG(LogTemp, Display, TEXT("The page says %s"), *Json);
}
