// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "Layout/Geometry.h"
#include "Styling/SlateBrush.h"

enum class ESlateDrawEffect : uint8
{
	None = 0,
	PreMultipliedAlpha = 1 << 1,
	DisabledEffect = 1 << 5
};

inline ESlateDrawEffect operator|(ESlateDrawEffect A, ESlateDrawEffect B)
{
	return static_cast<ESlateDrawEffect>(static_cast<uint8>(A) | static_cast<uint8>(B));
}

namespace Stub
{
	struct FBox
	{
		uint32 Layer;
		FVector2f Size;
		const FSlateBrush* Brush;
		ESlateDrawEffect Effects;
		FLinearColor Tint;
	};
}

/** What a frame draws. */
struct FSlateWindowElementList
{
	std::vector<Stub::FBox> StubBoxes;
};

struct FSlateDrawElement
{
	static void MakeBox(FSlateWindowElementList& Elements, uint32 Layer, const FPaintGeometry& Geometry, const FSlateBrush* Brush,
		ESlateDrawEffect Effects, const FLinearColor& Tint)
	{
		Elements.StubBoxes.push_back({ Layer, Geometry.StubSize, Brush, Effects, Tint });
	}
};
