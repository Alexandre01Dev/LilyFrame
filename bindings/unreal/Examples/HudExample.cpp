#include "HudExample.h"

#include "Engine/GameViewportClient.h"
#include "Engine/World.h"
#include "GameFramework/PlayerController.h"
#include "SLilyFrameView.h"

bool UInventoryExample::Use(const FString& Name)
{
	FItemExample* const Item = Items.FindByPredicate([&](const FItemExample& It) { return It.Name == Name; });
	if (!Item)
	{
		return false;
	}
	--Item->Count;
	Items.RemoveAll([](const FItemExample& It) { return It.Count == 0; });
	return true;
}

int32 UInventoryExample::PriceOf(const FString& Name) const
{
	const FItemExample* const Item = Items.FindByPredicate([&](const FItemExample& It) { return It.Name == Name; });
	return Item ? Item->Price : 0;
}

AHudExample::AHudExample()
{
	Inventory = CreateDefaultSubobject<UInventoryExample>(TEXT("Inventory"));
}

void AHudExample::BeginPlay()
{
	Super::BeginPlay();
	Page = FLilyFramePage::Open(TEXT("Hud/hud.fletx"), { .bTransparent = true });

	// What the page may ask of the game. (Froglet has checked the arguments.)
	Page->Define(TEXT("price"), [this](const TArray<TSharedPtr<FJsonValue>>& Arguments)
	{
		return LilyFrame::Value(Inventory->PriceOf(Arguments[0]->AsString()));
	});
	Page->Define(TEXT("use"), [this](const TArray<TSharedPtr<FJsonValue>>& Arguments)
	{
		if (Inventory->Use(Arguments[0]->AsString()))
		{
			SetHealth(Health + 20);
			ShowItems();
		}
		return nullptr;
	});

	// What the game gives the page.
	SetHealth(Health);
	ShowItems();

	Widget = SNew(SLilyFrameView).Page(Page);
	GetWorld()->GetGameViewport()->AddViewportWidgetContent(Widget.ToSharedRef());
	PlayerOwner->SetInputMode(FInputModeGameAndUI());
	PlayerOwner->SetShowMouseCursor(true);
}

void AHudExample::EndPlay(const EEndPlayReason::Type Reason)
{
	if (UGameViewportClient* const Viewport = GetWorld()->GetGameViewport(); Viewport && Widget)
	{
		Viewport->RemoveViewportWidgetContent(Widget.ToSharedRef());
	}
	if (Page)
	{
		// (Its functions hold this actor: from here on the page calls none.)
		Page->Close();
	}
	Super::EndPlay(Reason);
}

void AHudExample::SetHealth(int32 Value)
{
	Health = FMath::Clamp(Value, 0, 100);
	if (Page)
	{
		Page->SetInt(TEXT("health"), Health);
	}
}

void AHudExample::ShowItems()
{
	TArray<TSharedPtr<FJsonValue>> List;
	for (const FItemExample& Item : Inventory->Items)
	{
		const TSharedRef<FJsonObject> Shown = MakeShared<FJsonObject>();
		Shown->SetStringField(TEXT("name"), Item.Name);
		Shown->SetNumberField(TEXT("count"), Item.Count);
		Shown->SetStringField(TEXT("rank"), Item.Rank);
		List.Add(MakeShared<FJsonValueObject>(Shown));
	}
	Page->Set(TEXT("items"), List);
}
