// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "CoreMinimal.h"

class FSlateBrush
{
public:
	UObject* GetResourceObject() const { return ResourceObject; }

protected:
	UObject* ResourceObject = nullptr;
};
