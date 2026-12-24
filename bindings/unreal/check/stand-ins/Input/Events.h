// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "InputCoreTypes.h"
#include "Layout/Geometry.h"

struct FInputEvent
{
	bool IsShiftDown() const { return bStubShift; }
	bool IsControlDown() const { return bStubControl; }
	bool IsAltDown() const { return bStubAlt; }
	bool IsCommandDown() const { return bStubCommand; }
	bool IsRepeat() const { return bStubRepeat; }

	bool bStubShift = false;
	bool bStubControl = false;
	bool bStubAlt = false;
	bool bStubCommand = false;
	bool bStubRepeat = false;
};

struct FKeyEvent : FInputEvent
{
	FKey GetKey() const { return StubKey; }
	uint32 GetCharacter() const { return StubCharacter; }
	uint32 GetKeyCode() const { return StubCode; }

	FKey StubKey;
	uint32 StubCharacter = 0;
	uint32 StubCode = 0;
};

struct FCharacterEvent : FInputEvent
{
	TCHAR GetCharacter() const { return StubCharacter; }

	TCHAR StubCharacter = 0;
};

enum class EGestureEvent : uint8
{
	None,
	Scroll,
	Magnify
};

struct FPointerEvent : FInputEvent
{
	UE::Slate::FDeprecateVector2DResult GetScreenSpacePosition() const { return StubPlace; }
	FKey GetEffectingButton() const { return StubButton; }
	float GetWheelDelta() const { return StubWheel; }
	EGestureEvent GetGestureType() const { return StubGesture; }
	UE::Slate::FDeprecateVector2DResult GetGestureDelta() const { return StubDelta; }

	FVector2f StubPlace;
	FKey StubButton;
	float StubWheel = 0.0f;
	EGestureEvent StubGesture = EGestureEvent::None;
	FVector2f StubDelta;
};

struct FFocusEvent
{
};

struct FCaptureLostEvent
{
};
