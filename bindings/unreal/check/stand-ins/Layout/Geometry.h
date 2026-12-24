// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "CoreMinimal.h"

namespace UE::Slate
{
	/** What Slate gives and takes for a vector, of floats or of doubles. */
	struct FDeprecateVector2DResult : FVector2f
	{
		FDeprecateVector2DResult(const FVector2f& Vector) : FVector2f(Vector) {}
		operator FVector2D() const { return FVector2D(X, Y); }
	};
	struct FDeprecateVector2DParameter : FVector2f
	{
		FDeprecateVector2DParameter(const FVector2f& Vector) : FVector2f(Vector) {}
		FDeprecateVector2DParameter(const FVector2D& Vector) : FVector2f(Vector) {}
		FDeprecateVector2DParameter(const FDeprecateVector2DResult& Vector) : FVector2f(Vector) {}
	};
}

struct FSlateRect
{
	FSlateRect() = default;
	FSlateRect(float InLeft, float InTop, float InRight, float InBottom) : Left(InLeft), Top(InTop), Right(InRight), Bottom(InBottom) {}

	float Left = 0.0f;
	float Top = 0.0f;
	float Right = 0.0f;
	float Bottom = 0.0f;
};

struct FSlateLayoutTransform
{
};

struct FPaintGeometry
{
	const FVector2f StubSize;
};

/** A widget's place on the screen, whose pixels are Scale to a Slate unit. */
struct FGeometry
{
	typedef UE::Slate::FDeprecateVector2DResult FResult;
	typedef UE::Slate::FDeprecateVector2DParameter FParameter;

	FResult GetLocalSize() const { return StubSize; }
	FResult GetAbsoluteSize() const { return StubSize * Scale; }
	FResult GetAbsolutePosition() const { return StubPlace; }
	FResult AbsoluteToLocal(FParameter Place) const { return (Place - StubPlace) / Scale; }
	FResult LocalToAbsolute(FParameter Place) const { return Place * Scale + StubPlace; }
	FPaintGeometry ToPaintGeometry(const FParameter& Size, const FSlateLayoutTransform&) const { return { Size }; }

	float Scale = 1.0f;
	FVector2f StubSize;
	FVector2f StubPlace;
};
