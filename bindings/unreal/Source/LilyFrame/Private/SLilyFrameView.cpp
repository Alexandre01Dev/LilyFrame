#include "SLilyFrameView.h"

#include "Brushes/SlateImageBrush.h"
#include "Engine/Texture2D.h"
#include "Framework/Application/SlateApplication.h"
#include "GenericPlatform/ITextInputMethodSystem.h"
#include "HAL/PlatformApplicationMisc.h"
#include "InputCoreTypes.h"
#include "LilyFrameInputMethod.h"
#include "LilyFrameInternal.h"
#include "RHI.h"
#include "Rendering/DrawElements.h"

#if PLATFORM_WINDOWS
#include "Windows/WindowsHWrapper.h"
#endif

using LilyFrame::Report;

static uint32 ModsOf(const FInputEvent& Event)
{
#if PLATFORM_MAC
	// Slate calls Command Control on a Mac, and the other way round.
	const bool bControl = Event.IsCommandDown();
	const bool bSuper = Event.IsControlDown();
#else
	const bool bControl = Event.IsControlDown();
	const bool bSuper = Event.IsCommandDown();
#endif
	return (Event.IsShiftDown() ? LFE_MOD_SHIFT : 0) | (bControl ? LFE_MOD_CONTROL : 0) | (Event.IsAltDown() ? LFE_MOD_ALT : 0)
		| (bSuper ? LFE_MOD_SUPER : 0);
}

static int32 ButtonOf(const FPointerEvent& Event)
{
	const FKey Button = Event.GetEffectingButton();
	return Button == EKeys::LeftMouseButton ? LFE_BUTTON_LEFT
		: Button == EKeys::RightMouseButton ? LFE_BUTTON_RIGHT
		: Button == EKeys::MiddleMouseButton ? LFE_BUTTON_MIDDLE
		: INDEX_NONE;
}

static uint32 KeyOf(const FLilyFrameLibrary& Library, const FKeyEvent& Event)
{
	const std::string Name = LilyFrame::ToUtf8(Event.GetKey().ToString());
#if PLATFORM_WINDOWS
	// (Windows tells a virtual key, which follows the keyboard's language; its scan code is the place.)
	return LilyFrameKey(Library, Name, ::MapVirtualKeyW(Event.GetKeyCode(), MAPVK_VK_TO_VSC_EX), ELilyFrameKeyCodes::Windows);
#elif PLATFORM_MAC
	return LilyFrameKey(Library, Name, Event.GetKeyCode(), ELilyFrameKeyCodes::Mac);
#else
	return LilyFrameKey(Library, Name, 0, ELilyFrameKeyCodes::None);
#endif
}

/** The shortcuts that close or hide the application, which no page takes. Control is Command on a Mac (ModsOf). */
static bool IsTheSystems(const FKeyEvent& Event)
{
	const FKey Key = Event.GetKey();
#if PLATFORM_MAC
	return Event.IsControlDown() && (Key == EKeys::Q || Key == EKeys::H || Key == EKeys::M);
#else
	return Event.IsAltDown() && Key == EKeys::F4;
#endif
}

static bool IsPaste(const FKeyEvent& Event)
{
	return (Event.IsControlDown() && !Event.IsAltDown() && Event.GetKey() == EKeys::V) || (Event.IsShiftDown() && Event.GetKey() == EKeys::Insert);
}

static EMouseCursor::Type CursorOf(const FString& Name)
{
	static const TMap<FString, EMouseCursor::Type> Cursors = {
		{ TEXT("none"), EMouseCursor::None },
		{ TEXT("pointer"), EMouseCursor::Hand },
		{ TEXT("text"), EMouseCursor::TextEditBeam },
		{ TEXT("vertical-text"), EMouseCursor::TextEditBeam },
		{ TEXT("crosshair"), EMouseCursor::Crosshairs },
		{ TEXT("cell"), EMouseCursor::Crosshairs },
		{ TEXT("move"), EMouseCursor::CardinalCross },
		{ TEXT("all-scroll"), EMouseCursor::CardinalCross },
		{ TEXT("grab"), EMouseCursor::GrabHand },
		{ TEXT("grabbing"), EMouseCursor::GrabHandClosed },
		{ TEXT("not-allowed"), EMouseCursor::SlashedCircle },
		{ TEXT("no-drop"), EMouseCursor::SlashedCircle },
		{ TEXT("col-resize"), EMouseCursor::ResizeLeftRight },
		{ TEXT("ew-resize"), EMouseCursor::ResizeLeftRight },
		{ TEXT("e-resize"), EMouseCursor::ResizeLeftRight },
		{ TEXT("w-resize"), EMouseCursor::ResizeLeftRight },
		{ TEXT("row-resize"), EMouseCursor::ResizeUpDown },
		{ TEXT("ns-resize"), EMouseCursor::ResizeUpDown },
		{ TEXT("n-resize"), EMouseCursor::ResizeUpDown },
		{ TEXT("s-resize"), EMouseCursor::ResizeUpDown },
		{ TEXT("nwse-resize"), EMouseCursor::ResizeSouthEast },
		{ TEXT("nw-resize"), EMouseCursor::ResizeSouthEast },
		{ TEXT("se-resize"), EMouseCursor::ResizeSouthEast },
		{ TEXT("nesw-resize"), EMouseCursor::ResizeSouthWest },
		{ TEXT("ne-resize"), EMouseCursor::ResizeSouthWest },
		{ TEXT("sw-resize"), EMouseCursor::ResizeSouthWest }
	};
	const EMouseCursor::Type* const Found = Cursors.Find(Name);
	return Found ? *Found : EMouseCursor::Default;
}

static FVector2f PlaceOf(const FGeometry& Geometry, const FPointerEvent& Event)
{
	return FVector2f(Geometry.AbsoluteToLocal(Event.GetScreenSpacePosition()));
}

/** A length in whole CSS pixels that covers a widget's: a part of a pixel at the edge is cut, not squeezed. */
static uint32 WholePixels(float Length)
{
	return FMath::Max(1, FMath::CeilToInt(Length - 0.01f));
}

SLilyFrameView::SLilyFrameView()
{
	SetCanTick(false);
}

SLilyFrameView::~SLilyFrameView()
{
	if (Page)
	{
		Page->OnEvent.RemoveAll(this);
		Page->OnTurn.RemoveAll(this);
	}
	if (InputMethod && FSlateApplication::IsInitialized())
	{
		if (ITextInputMethodSystem* const System = FSlateApplication::Get().GetTextInputMethodSystem())
		{
			const TSharedRef<ITextInputMethodContext> Context = InputMethod.ToSharedRef();
			if (System->IsActiveContext(Context))
			{
				System->DeactivateContext(Context);
			}
			System->UnregisterContext(Context);
		}
	}
}

void SLilyFrameView::Construct(const FArguments& InArgs)
{
	Page = InArgs._Page;
	WantedSize = InArgs._DesiredSize;
	SetClipping(EWidgetClipping::ClipToBounds);
	if (Page)
	{
		Page->OnEvent.AddSP(this, &SLilyFrameView::Hear);
		Page->OnTurn.AddSP(this, &SLilyFrameView::OnTurn);
		// (It may have a picture already.)
		Page->TurnIn(0.0);
	}

	if (ITextInputMethodSystem* const System = FSlateApplication::Get().GetTextInputMethodSystem())
	{
		InputMethod = MakeShared<FLilyFrameInputMethod>(SharedThis(this));
		InputMethodNotifier = System->RegisterContext(InputMethod.ToSharedRef());
	}
}

void SLilyFrameView::Hear(const lfe_event& Event, const FString& Text)
{
	switch (Event.kind)
	{
	case LFE_EVENT_CURSOR:
		PageCursor = CursorOf(Text);
		break;
	case LFE_EVENT_CLIPBOARD:
		FPlatformApplicationMisc::ClipboardCopy(*Text);
		break;
	case LFE_EVENT_CARET:
		if (Event.value)
		{
			Caret = FSlateRect(Event.x, Event.y, Event.x + Event.width, Event.y + Event.height);
		}
		else
		{
			Caret.Reset();
		}
		UpdateInputMethod();
		break;
	default:
		break;
	}
}

void SLilyFrameView::OnTurn()
{
	if (GetView() && !TakePicture())
	{
		Page->TurnIn(0.0);
	}
}

bool SLilyFrameView::TakePicture()
{
	FLilyFrameView* const View = GetView();
	lfe_frame Frame;
	const FLilyFrameError Error = View->Acquire(PictureNumber, Frame);
	if (Error.Status == LFE_TOO_MANY)
	{
		return false;
	}
	if (!Report(Error) || Frame.token == 0)
	{
		return true;
	}

	if (!Texture || Texture->GetSizeX() != static_cast<int32>(Frame.width) || Texture->GetSizeY() != static_cast<int32>(Frame.height))
	{
		UTexture2D* const Made = UTexture2D::CreateTransient(Frame.width, Frame.height, PF_B8G8R8A8);
		if (Made)
		{
			Made->SRGB = true;
			Made->NeverStream = true;
			Made->LODGroup = TEXTUREGROUP_UI;
			Made->UpdateResource();
			PictureBrush = FSlateImageBrush(Made, FVector2D(Frame.width, Frame.height));
		}
		Texture.Reset(Made);
		Frame.dirty_count = 1;
		Frame.dirty[0] = { 0, 0, Frame.width, Frame.height };
	}
	PictureNumber = Frame.number;
	PictureScale = Frame.scale;

	const FLilyFrameLibrary& Library = View->GetLibrary();
	if (!Texture || !Texture->GetResource())
	{
		// (Nothing is drawn in this process, a server's: the update would drop the picture without giving it back.)
		Library.view_release(Frame.token);
		return true;
	}
	FUpdateTextureRegion2D* const Regions = new FUpdateTextureRegion2D[Frame.dirty_count];
	for (uint32 Index = 0; Index < Frame.dirty_count; ++Index)
	{
		const lfe_rect& Rect = Frame.dirty[Index];
		Regions[Index] = FUpdateTextureRegion2D(Rect.x, Rect.y, Rect.x, Rect.y, Rect.width, Rect.height);
	}
	// The render thread reads the library's own pixels, later. They and the regions stay until it has, whatever ends before.
	Texture->UpdateTextureRegions(0, Frame.dirty_count, Regions, Frame.stride, 4, const_cast<uint8*>(Frame.pixels),
		[&Library, Token = Frame.token](uint8*, const FUpdateTextureRegion2D* Done)
		{
			Library.view_release(Token);
			delete[] Done;
		});

	Invalidate(EInvalidateWidgetReason::Paint);
	// An editor nobody touches stops drawing: a timer for one frame starts it again.
	if (!Repaint.IsValid())
	{
		Repaint = RegisterActiveTimer(0.0f, FWidgetActiveTimerDelegate::CreateLambda([](double, float) { return EActiveTimerReturnType::Stop; }));
	}
	return true;
}

int32 SLilyFrameView::OnPaint(const FPaintArgs&, const FGeometry& AllottedGeometry, const FSlateRect&,
	FSlateWindowElementList& OutDrawElements, int32 LayerId, const FWidgetStyle& InWidgetStyle, bool bParentEnabled) const
{
	const FVector2f Room = FVector2f(AllottedGeometry.GetLocalSize());
	FLilyFrameView* const View = GetView();
	if (View && Room.X >= 1.0f && Room.Y >= 1.0f)
	{
		// (The library's own limits for a scale.)
		Report(View->Resize(WholePixels(Room.X), WholePixels(Room.Y), FMath::Clamp(AllottedGeometry.Scale, 0.25f, 8.0f)));
	}
	if (Texture)
	{
		// The last picture has its own size until the page has drawn the new one. It is premultiplied as it is stored, and
		// the tint is applied in linear light: a fade by A is one of about A to the power 2.2 there.
		const FVector2f Size = FVector2f(Texture->GetSizeX(), Texture->GetSizeY()) / PictureScale;
		const FLinearColor Tint = InWidgetStyle.GetColorAndOpacityTint();
		const float Fade = FMath::Pow(Tint.A, 2.2f);
		const ESlateDrawEffect Effects = ESlateDrawEffect::PreMultipliedAlpha
			| (ShouldBeEnabled(bParentEnabled) ? ESlateDrawEffect::None : ESlateDrawEffect::DisabledEffect);
		FSlateDrawElement::MakeBox(OutDrawElements, LayerId, AllottedGeometry.ToPaintGeometry(Size, FSlateLayoutTransform()), &PictureBrush, Effects,
			FLinearColor(Tint.R * Fade, Tint.G * Fade, Tint.B * Fade, Tint.A));
	}
	return LayerId;
}

FVector2D SLilyFrameView::ComputeDesiredSize(float) const
{
	return WantedSize;
}

bool SLilyFrameView::SupportsKeyboardFocus() const
{
	return true;
}

FReply SLilyFrameView::OnFocusReceived(const FGeometry&, const FFocusEvent&)
{
	bFocused = true;
	if (FLilyFrameView* const View = GetView())
	{
		Report(View->Focus(true));
	}
	UpdateInputMethod();
	return FReply::Handled();
}

void SLilyFrameView::OnFocusLost(const FFocusEvent& InFocusEvent)
{
	SLeafWidget::OnFocusLost(InFocusEvent);
	bFocused = false;
	UpdateInputMethod();
	if (FLilyFrameView* const View = GetView())
	{
		Report(Keyboard.Flush(*View));
		Report(View->Focus(false));
	}
}

void SLilyFrameView::UpdateInputMethod()
{
	ITextInputMethodSystem* const System = InputMethod ? FSlateApplication::Get().GetTextInputMethodSystem() : nullptr;
	if (!System)
	{
		return;
	}
	const TSharedRef<ITextInputMethodContext> Context = InputMethod.ToSharedRef();
	const bool bTyping = GetView() && bFocused && Caret.IsSet();
	if (bTyping && !System->IsActiveContext(Context))
	{
		System->ActivateContext(Context);
	}
	else if (!bTyping && System->IsActiveContext(Context))
	{
		if (InputMethodNotifier && InputMethod->IsComposing())
		{
			InputMethodNotifier->CancelComposition();
		}
		System->DeactivateContext(Context);
	}
	if (bTyping && InputMethodNotifier)
	{
		InputMethodNotifier->NotifyLayoutChanged(ITextInputMethodChangeNotifier::ELayoutChangeType::Changed);
	}
}

bool SLilyFrameView::IsOver(const FVector2f& Place) const
{
	const FLilyFrameView* const View = GetView();
	return View && (!Page->GetOptions().bTransparent || Pressed != 0 || View->HasSomethingAt(Place.X, Place.Y));
}

FReply SLilyFrameView::OnMouseMove(const FGeometry& MyGeometry, const FPointerEvent& MouseEvent)
{
	const FVector2f Place = PlaceOf(MyGeometry, MouseEvent);
	if (FLilyFrameView* const View = GetView())
	{
		Report(View->Pointer(LFE_POINTER_MOVE, Place.X, Place.Y, 0, ModsOf(MouseEvent)));
	}
	return IsOver(Place) ? FReply::Handled() : FReply::Unhandled();
}

void SLilyFrameView::OnMouseLeave(const FPointerEvent& MouseEvent)
{
	SLeafWidget::OnMouseLeave(MouseEvent);
	if (FLilyFrameView* const View = GetView(); View && Pressed == 0)
	{
		Report(View->Pointer(LFE_POINTER_LEAVE, 0, 0, 0, 0));
	}
}

FReply SLilyFrameView::OnMouseButtonDown(const FGeometry& MyGeometry, const FPointerEvent& MouseEvent)
{
	const FVector2f Place = PlaceOf(MyGeometry, MouseEvent);
	const int32 Button = ButtonOf(MouseEvent);
	if (Button == INDEX_NONE || !IsOver(Place))
	{
		return FReply::Unhandled();
	}
	Pressed |= 1u << Button;
	Report(GetView()->Pointer(LFE_POINTER_DOWN, Place.X, Place.Y, Button, ModsOf(MouseEvent)));
	return FReply::Handled().CaptureMouse(SharedThis(this)).SetUserFocus(SharedThis(this), EFocusCause::Mouse);
}

FReply SLilyFrameView::OnMouseButtonDoubleClick(const FGeometry& MyGeometry, const FPointerEvent& MouseEvent)
{
	// Slate gives this one in place of the second press; the page counts its clicks itself.
	return OnMouseButtonDown(MyGeometry, MouseEvent);
}

FReply SLilyFrameView::OnMouseButtonUp(const FGeometry& MyGeometry, const FPointerEvent& MouseEvent)
{
	const int32 Button = ButtonOf(MouseEvent);
	if (Button == INDEX_NONE || !(Pressed & (1u << Button)))
	{
		return FReply::Unhandled();
	}
	Pressed &= ~(1u << Button);
	if (FLilyFrameView* const View = GetView())
	{
		const FVector2f Place = PlaceOf(MyGeometry, MouseEvent);
		Report(View->Pointer(LFE_POINTER_UP, Place.X, Place.Y, Button, ModsOf(MouseEvent)));
	}
	return Pressed ? FReply::Handled() : FReply::Handled().ReleaseMouseCapture();
}

void SLilyFrameView::OnMouseCaptureLost(const FCaptureLostEvent& CaptureLostEvent)
{
	SLeafWidget::OnMouseCaptureLost(CaptureLostEvent);
	// The buttons still down will not be told as they go up: they do so here, away from all that could take a click.
	FLilyFrameView* const View = GetView();
	for (uint32 Button = LFE_BUTTON_LEFT; View && Button <= LFE_BUTTON_MIDDLE; ++Button)
	{
		if (Pressed & (1u << Button))
		{
			Report(View->Pointer(LFE_POINTER_UP, -1.0f, -1.0f, Button, 0));
		}
	}
	Pressed = 0;
}

FReply SLilyFrameView::OnMouseWheel(const FGeometry& MyGeometry, const FPointerEvent& MouseEvent)
{
	const FVector2f Place = PlaceOf(MyGeometry, MouseEvent);
	if (!IsOver(Place))
	{
		return FReply::Unhandled();
	}
	// (Slate's wheel is positive away from the user, the page's towards its end.)
	Report(GetView()->Wheel(Place.X, Place.Y, 0.0f, -MouseEvent.GetWheelDelta(), LFE_WHEEL_NOTCHES, ModsOf(MouseEvent)));
	return FReply::Handled();
}

FReply SLilyFrameView::OnTouchGesture(const FGeometry& MyGeometry, const FPointerEvent& GestureEvent)
{
	const FVector2f Place = PlaceOf(MyGeometry, GestureEvent);
	if (GestureEvent.GetGestureType() != EGestureEvent::Scroll || !IsOver(Place))
	{
		return FReply::Unhandled();
	}
	const FVector2f Delta = FVector2f(GestureEvent.GetGestureDelta());
	Report(GetView()->Wheel(Place.X, Place.Y, -Delta.X, -Delta.Y, LFE_WHEEL_PIXELS, ModsOf(GestureEvent)));
	return FReply::Handled();
}

FCursorReply SLilyFrameView::OnCursorQuery(const FGeometry& MyGeometry, const FPointerEvent& CursorEvent) const
{
	return IsOver(PlaceOf(MyGeometry, CursorEvent)) ? FCursorReply::Cursor(PageCursor) : FCursorReply::Unhandled();
}

FReply SLilyFrameView::OnKeyDown(const FGeometry&, const FKeyEvent& InKeyEvent)
{
	FLilyFrameView* const View = GetView();
	const uint32 Key = View ? KeyOf(View->GetLibrary(), InKeyEvent) : 0;
	if (!View || (Key == 0 && InKeyEvent.GetCharacter() == 0) || IsTheSystems(InKeyEvent))
	{
		return FReply::Unhandled();
	}
	if (IsPaste(InKeyEvent))
	{
		FString Held;
		FPlatformApplicationMisc::ClipboardPaste(Held);
		Report(View->Clipboard(LilyFrame::ToUtf8(Held)));
	}
	Report(Keyboard.Down(*View, Key, ModsOf(InKeyEvent), InKeyEvent.IsRepeat(), InKeyEvent.GetCharacter()));
	return FReply::Handled();
}

FReply SLilyFrameView::OnKeyChar(const FGeometry&, const FCharacterEvent& InCharacterEvent)
{
	FLilyFrameView* const View = GetView();
	if (!View)
	{
		return FReply::Unhandled();
	}
	Report(Keyboard.Typed(*View, InCharacterEvent.GetCharacter()));
	return FReply::Handled();
}

FReply SLilyFrameView::OnKeyUp(const FGeometry&, const FKeyEvent& InKeyEvent)
{
	FLilyFrameView* const View = GetView();
	const uint32 Key = View ? KeyOf(View->GetLibrary(), InKeyEvent) : 0;
	if (Key == 0)
	{
		return FReply::Unhandled();
	}
	Report(Keyboard.Up(*View, Key, ModsOf(InKeyEvent)));
	return FReply::Handled();
}
