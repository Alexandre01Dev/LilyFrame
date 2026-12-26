// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "CoreMinimal.h"
#include "GenericPlatform/ICursor.h"

class SWidget;

enum class EFocusCause : uint8
{
	Mouse
};

class FReply
{
public:
	static FReply Handled() { return FReply(true); }
	static FReply Unhandled() { return FReply(false); }
	bool IsEventHandled() const { return bHandled; }

	FReply& CaptureMouse(const TSharedRef<SWidget>& Widget)
	{
		StubCaptor = Widget;
		return *this;
	}
	FReply& ReleaseMouseCapture()
	{
		bStubReleased = true;
		return *this;
	}
	FReply& SetUserFocus(const TSharedRef<SWidget>& Widget, EFocusCause)
	{
		StubFocused = Widget;
		return *this;
	}

	/** The widgets that are to have the mouse and the keys, and whether the mouse is let go. */
	TSharedPtr<SWidget> StubCaptor;
	TSharedPtr<SWidget> StubFocused;
	bool bStubReleased = false;

private:
	explicit FReply(bool bInHandled) : bHandled(bInHandled) {}

	bool bHandled;
};

class FCursorReply
{
public:
	static FCursorReply Cursor(EMouseCursor::Type Type) { return FCursorReply(true, Type); }
	static FCursorReply Unhandled() { return FCursorReply(false, EMouseCursor::Default); }
	bool IsEventHandled() const { return bHandled; }
	EMouseCursor::Type GetCursorType() const { return CursorType; }

private:
	FCursorReply(bool bInHandled, EMouseCursor::Type InType) : bHandled(bInHandled), CursorType(InType) {}

	bool bHandled;
	EMouseCursor::Type CursorType;
};
