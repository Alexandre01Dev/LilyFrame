// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "Input/Events.h"
#include "Input/Reply.h"
#include "Rendering/DrawElements.h"

struct FPaintArgs
{
};

struct FWidgetStyle
{
	const FLinearColor& GetColorAndOpacityTint() const { return StubTint; }

	FLinearColor StubTint = FLinearColor(1.0f, 1.0f, 1.0f, 1.0f);
};

enum class EActiveTimerReturnType : uint8
{
	Stop,
	Continue
};
typedef TDelegate<EActiveTimerReturnType(double, float)> FWidgetActiveTimerDelegate;

class FActiveTimerHandle
{
public:
	const FWidgetActiveTimerDelegate StubDelegate;
};

enum class EInvalidateWidgetReason : uint8
{
	Paint
};

enum class EWidgetClipping : uint8
{
	ClipToBounds
};

class SWidget : public TSharedFromThis<SWidget>
{
public:
	virtual ~SWidget() = default;
	virtual int32 OnPaint(const FPaintArgs&, const FGeometry&, const FSlateRect&, FSlateWindowElementList&, int32 LayerId, const FWidgetStyle&, bool) const
	{
		return LayerId;
	}
	virtual FVector2D ComputeDesiredSize(float) const { return {}; }
	virtual bool SupportsKeyboardFocus() const { return false; }
	virtual FReply OnFocusReceived(const FGeometry&, const FFocusEvent&) { return FReply::Unhandled(); }
	virtual void OnFocusLost(const FFocusEvent&) {}
	virtual FReply OnMouseMove(const FGeometry&, const FPointerEvent&) { return FReply::Unhandled(); }
	virtual void OnMouseLeave(const FPointerEvent&) {}
	virtual FReply OnMouseButtonDown(const FGeometry&, const FPointerEvent&) { return FReply::Unhandled(); }
	virtual FReply OnMouseButtonDoubleClick(const FGeometry&, const FPointerEvent&) { return FReply::Unhandled(); }
	virtual FReply OnMouseButtonUp(const FGeometry&, const FPointerEvent&) { return FReply::Unhandled(); }
	virtual void OnMouseCaptureLost(const FCaptureLostEvent&) {}
	virtual FReply OnMouseWheel(const FGeometry&, const FPointerEvent&) { return FReply::Unhandled(); }
	virtual FReply OnTouchGesture(const FGeometry&, const FPointerEvent&) { return FReply::Unhandled(); }
	virtual FCursorReply OnCursorQuery(const FGeometry&, const FPointerEvent&) const { return FCursorReply::Unhandled(); }
	virtual FReply OnKeyDown(const FGeometry&, const FKeyEvent&) { return FReply::Unhandled(); }
	virtual FReply OnKeyChar(const FGeometry&, const FCharacterEvent&) { return FReply::Unhandled(); }
	virtual FReply OnKeyUp(const FGeometry&, const FKeyEvent&) { return FReply::Unhandled(); }

	const FGeometry& GetCachedGeometry() const { return StubGeometry; }
	void SetClipping(EWidgetClipping) {}
	void Invalidate(EInvalidateWidgetReason) { ++StubInvalidated; }
	TSharedRef<FActiveTimerHandle> RegisterActiveTimer(float, const FWidgetActiveTimerDelegate& Delegate)
	{
		const TSharedRef<FActiveTimerHandle> Timer = MakeShared<FActiveTimerHandle>(FActiveTimerHandle{ Delegate });
		StubTimers.push_back(Timer);
		return Timer;
	}

	FGeometry StubGeometry;
	/** How often it asked to be painted. */
	int32 StubInvalidated = 0;
	std::vector<TSharedRef<FActiveTimerHandle>> StubTimers;
	bool bStubTicks = true;

protected:
	void SetCanTick(bool bTicks) { bStubTicks = bTicks; }
	bool ShouldBeEnabled(bool bParentEnabled) const { return bParentEnabled; }
};
