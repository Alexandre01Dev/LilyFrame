// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "Layout/Geometry.h"
#include "Styling/SlateBrush.h"

struct FSlateImageBrush : FSlateBrush
{
	FSlateImageBrush(UObject* InResourceObject, const UE::Slate::FDeprecateVector2DParameter&) { ResourceObject = InResourceObject; }
};
