// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "GameFramework/Actor.h"

struct FInputModeGameAndUI
{
};

class APlayerController : public AActor
{
public:
	void SetInputMode(const FInputModeGameAndUI&) {}
	void SetShowMouseCursor(bool bShow) { bStubCursor = bShow; }

	bool bStubCursor = false;
};
