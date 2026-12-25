#pragma once

#include "CoreMinimal.h"
#include "Blueprint/UserWidget.h"
#include "MenuExample.generated.h"

class ULilyFrameWidget;

/** A menu in HTML (Content/Menu), in UMG: CreateWidget<UMenuExample>(PlayerController)->AddToViewport(). */
UCLASS(Config = GameUserSettings)
class UMenuExample : public UUserWidget
{
	GENERATED_BODY()

protected:
	virtual void NativeOnInitialized() override;

private:
	UFUNCTION()
	void OnValueChanged(const FString& Name, const FString& Json);
	UFUNCTION()
	void OnCall(const FString& Name, const FString& ArgumentsJson, int32 Ask);

	/** What the menu changes, kept with the player's settings. */
	UPROPERTY(Config)
	FString PlayerName = TEXT("Zo");
	UPROPERTY(Config)
	int32 Volume = 50;

	UPROPERTY()
	TObjectPtr<ULilyFrameWidget> Menu;
};
