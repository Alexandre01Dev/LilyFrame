// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "UObject/Object.h"

class UGameViewportClient;

class UWorld : public UObject
{
public:
	UGameViewportClient* GetGameViewport() const { return StubViewport; }

	UGameViewportClient* StubViewport = nullptr;
};
