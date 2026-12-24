#pragma once

#include "CoreMinimal.h"
#include "GenericPlatform/ICursor.h"
#include "LilyFrameKeys.h"
#include "LilyFramePage.h"
#include "Styling/SlateBrush.h"
#include "UObject/StrongObjectPtr.h"
#include "Widgets/DeclarativeSyntaxSupport.h"
#include "Widgets/SLeafWidget.h"

class FActiveTimerHandle;
class FLilyFrameInputMethod;
class ITextInputMethodChangeNotifier;
class UTexture2D;

/**
 * Shows an FLilyFramePage in Slate, and gives it the mouse, the keys and the size. One widget at a time shows a page. A CSS pixel
 * is a Slate unit, and the picture has the screen's own pixels, whatever the DPI. The widget never ticks: it works when the page
 * wakes it, when it is painted and when the user acts.
 */
class LILYFRAME_API SLilyFrameView : public SLeafWidget
{
public:
	SLATE_BEGIN_ARGS(SLilyFrameView)
		: _DesiredSize(FVector2D(640, 480))
	{}
		SLATE_ARGUMENT(TSharedPtr<FLilyFramePage>, Page)
		SLATE_ARGUMENT(FVector2D, DesiredSize)
	SLATE_END_ARGS()

	SLilyFrameView();
	virtual ~SLilyFrameView() override;

	void Construct(const FArguments& InArgs);

	//~ Begin SWidget Interface
	virtual int32 OnPaint(const FPaintArgs& Args, const FGeometry& AllottedGeometry, const FSlateRect& MyCullingRect,
		FSlateWindowElementList& OutDrawElements, int32 LayerId, const FWidgetStyle& InWidgetStyle, bool bParentEnabled) const override;
	virtual FVector2D ComputeDesiredSize(float LayoutScaleMultiplier) const override;
	virtual bool SupportsKeyboardFocus() const override;
	virtual FReply OnFocusReceived(const FGeometry& MyGeometry, const FFocusEvent& InFocusEvent) override;
	virtual void OnFocusLost(const FFocusEvent& InFocusEvent) override;
	virtual FReply OnMouseMove(const FGeometry& MyGeometry, const FPointerEvent& MouseEvent) override;
	virtual void OnMouseLeave(const FPointerEvent& MouseEvent) override;
	virtual FReply OnMouseButtonDown(const FGeometry& MyGeometry, const FPointerEvent& MouseEvent) override;
	virtual FReply OnMouseButtonDoubleClick(const FGeometry& MyGeometry, const FPointerEvent& MouseEvent) override;
	virtual FReply OnMouseButtonUp(const FGeometry& MyGeometry, const FPointerEvent& MouseEvent) override;
	virtual void OnMouseCaptureLost(const FCaptureLostEvent& CaptureLostEvent) override;
	virtual FReply OnMouseWheel(const FGeometry& MyGeometry, const FPointerEvent& MouseEvent) override;
	virtual FReply OnTouchGesture(const FGeometry& MyGeometry, const FPointerEvent& GestureEvent) override;
	virtual FCursorReply OnCursorQuery(const FGeometry& MyGeometry, const FPointerEvent& CursorEvent) const override;
	virtual FReply OnKeyDown(const FGeometry& MyGeometry, const FKeyEvent& InKeyEvent) override;
	virtual FReply OnKeyChar(const FGeometry& MyGeometry, const FCharacterEvent& InCharacterEvent) override;
	virtual FReply OnKeyUp(const FGeometry& MyGeometry, const FKeyEvent& InKeyEvent) override;
	//~ End SWidget Interface

private:
	friend class FLilyFrameInputMethod;

	/** The page's view, null when it has none. */
	FLilyFrameView* GetView() const { return Page ? Page->GetView() : nullptr; }
	void Hear(const lfe_event& Event, const FString& Text);
	void OnTurn();
	/** Sends the newest picture to the texture. False when it has to be tried again: the render thread is late. */
	bool TakePicture();
	/** Whether the pointer is the page's there: always, but where a transparent page has painted nothing. */
	bool IsOver(const FVector2f& Place) const;
	/** Tells the system's input method whether a field is being typed in, and where. */
	void UpdateInputMethod();

	TSharedPtr<FLilyFramePage> Page;
	FVector2D WantedSize;

	/** The picture the texture has, its pixels for a CSS pixel, and the brush that draws it. */
	uint64 PictureNumber = 0;
	float PictureScale = 1.0f;
	TStrongObjectPtr<UTexture2D> Texture;
	FSlateBrush PictureBrush;
	TWeakPtr<FActiveTimerHandle> Repaint;

	/** The mouse's buttons the page has down, a bit each. */
	uint32 Pressed = 0;
	EMouseCursor::Type PageCursor = EMouseCursor::Default;
	FLilyFrameKeyboard Keyboard;
	bool bFocused = false;
	/** The caret of the field being typed in, in CSS pixels. */
	TOptional<FSlateRect> Caret;
	TSharedPtr<FLilyFrameInputMethod> InputMethod;
	TSharedPtr<ITextInputMethodChangeNotifier> InputMethodNotifier;
};
