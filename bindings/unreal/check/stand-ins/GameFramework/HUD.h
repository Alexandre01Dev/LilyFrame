// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "GameFramework/Actor.h"

class APlayerController;

class AHUD : public AActor
{
public:
	typedef AHUD Super;

	APlayerController* PlayerOwner = nullptr;
};
