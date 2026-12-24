#pragma once

#include "CoreMinimal.h"
#include "GameFramework/HUD.h"
#include "PageExample.generated.h"

class FLilyFramePage;
class SLilyFrameView;

/** Any page of HTML (Content/Page), not bound to the game: messages go to its scripts, and come from them. */
UCLASS()
class APageExample : public AHUD
{
	GENERATED_BODY()

protected:
	virtual void BeginPlay() override;
	virtual void EndPlay(const EEndPlayReason::Type Reason) override;

private:
	void OnMessage(const FString& Json);

	TSharedPtr<FLilyFramePage> Page;
	TSharedPtr<SLilyFrameView> Widget;
};
