#pragma once

#include "CoreMinimal.h"
#include "Components/ActorComponent.h"
#include "GameFramework/HUD.h"
#include "HudExample.generated.h"

class FLilyFramePage;
class SLilyFrameView;

struct FItemExample
{
	FString Name;
	int32 Count;
	FString Rank;
	int32 Price;
};

/** What a player carries. */
UCLASS()
class UInventoryExample : public UActorComponent
{
	GENERATED_BODY()

public:
	/** Uses one item of this name. False when there is none. */
	bool Use(const FString& Name);
	int32 PriceOf(const FString& Name) const;

	TArray<FItemExample> Items = { { TEXT("Sword"), 1, TEXT("rare"), 250 }, { TEXT("Potion"), 5, TEXT("common"), 12 } };
};

/** A health bar and a bag over the game, in Froglet and MOSS (Content/Hud): the game mode's HUD Class. */
UCLASS()
class AHudExample : public AHUD
{
	GENERATED_BODY()

public:
	AHudExample();

	UFUNCTION(BlueprintCallable, Category = "Hud")
	void SetHealth(int32 Value);

protected:
	virtual void BeginPlay() override;
	virtual void EndPlay(const EEndPlayReason::Type Reason) override;

private:
	void ShowItems();

	UPROPERTY()
	TObjectPtr<UInventoryExample> Inventory;
	int32 Health = 25;

	TSharedPtr<FLilyFramePage> Page;
	TSharedPtr<SLilyFrameView> Widget;
};
