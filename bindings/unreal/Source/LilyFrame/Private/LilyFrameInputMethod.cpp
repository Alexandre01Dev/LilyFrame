#include "LilyFrameInputMethod.h"

#include "Framework/Application/SlateApplication.h"
#include "LilyFrameInternal.h"
#include "SLilyFrameView.h"
#include "Widgets/SWindow.h"

FLilyFrameInputMethod::FLilyFrameInputMethod(const TSharedRef<SLilyFrameView>& InOwner)
	: Owner(InOwner)
{
}

bool FLilyFrameInputMethod::IsComposing()
{
	return bComposing;
}

bool FLilyFrameInputMethod::IsReadOnly()
{
	return false;
}

uint32 FLilyFrameInputMethod::GetTextLength()
{
	return Text.Len();
}

void FLilyFrameInputMethod::GetSelectionRange(uint32& BeginIndex, uint32& Length, ECaretPosition& CaretPosition)
{
	BeginIndex = SelectionBegin;
	Length = SelectionLength;
	CaretPosition = SelectionCaret;
}

void FLilyFrameInputMethod::SetSelectionRange(const uint32 BeginIndex, const uint32 Length, const ECaretPosition CaretPosition)
{
	SelectionBegin = FMath::Min<uint32>(BeginIndex, Text.Len());
	SelectionLength = FMath::Min<uint32>(Length, Text.Len() - SelectionBegin);
	SelectionCaret = CaretPosition;
	Show();
}

void FLilyFrameInputMethod::GetTextInRange(const uint32 BeginIndex, const uint32 Length, FString& OutString)
{
	OutString = Text.Mid(BeginIndex, Length);
}

void FLilyFrameInputMethod::SetTextInRange(const uint32 BeginIndex, const uint32 Length, const FString& InString)
{
	Text = Text.Left(BeginIndex) + InString + Text.Mid(BeginIndex + Length);
	SelectionBegin = FMath::Min<uint32>(BeginIndex + InString.Len(), Text.Len());
	SelectionLength = 0;
	if (bComposing)
	{
		Show();
	}
	else
	{
		// (Chosen in a panel of the system's, an emoji for one: there is nothing to wait for.)
		EndComposition();
	}
}

int32 FLilyFrameInputMethod::GetCharacterIndexFromPoint(const FVector2D&)
{
	return INDEX_NONE;
}

bool FLilyFrameInputMethod::GetTextBounds(const uint32, const uint32, FVector2D& Position, FVector2D& Size)
{
	const TSharedPtr<SLilyFrameView> Widget = Owner.Pin();
	if (!Widget || !Widget->Caret.IsSet())
	{
		GetScreenBounds(Position, Size);
		return true;
	}
	const FSlateRect& Caret = Widget->Caret.GetValue();
	const FGeometry& Geometry = Widget->GetCachedGeometry();
	Position = FVector2D(Geometry.LocalToAbsolute(FVector2f(Caret.Left, Caret.Top)));
	Size = FVector2D(Caret.Right - Caret.Left, Caret.Bottom - Caret.Top) * Geometry.Scale;
	return false; // Not cut.
}

void FLilyFrameInputMethod::GetScreenBounds(FVector2D& Position, FVector2D& Size)
{
	const TSharedPtr<SLilyFrameView> Widget = Owner.Pin();
	Position = Widget ? FVector2D(Widget->GetCachedGeometry().GetAbsolutePosition()) : FVector2D::ZeroVector;
	Size = Widget ? FVector2D(Widget->GetCachedGeometry().GetAbsoluteSize()) : FVector2D::ZeroVector;
}

TSharedPtr<FGenericWindow> FLilyFrameInputMethod::GetWindow()
{
	const TSharedPtr<SLilyFrameView> Widget = Owner.Pin();
	const TSharedPtr<SWindow> Window = Widget ? FSlateApplication::Get().FindWidgetWindow(Widget.ToSharedRef()) : nullptr;
	return Window ? Window->GetNativeWindow() : nullptr;
}

void FLilyFrameInputMethod::BeginComposition()
{
	bComposing = true;
}

void FLilyFrameInputMethod::UpdateCompositionRange(const int32, const uint32)
{
	// (All of the text is the composition.)
}

void FLilyFrameInputMethod::EndComposition()
{
	const std::string Typed = LilyFrame::ToUtf8(Text);
	Text.Empty();
	SelectionBegin = SelectionLength = 0;
	bComposing = false;
	const TSharedPtr<SLilyFrameView> Widget = Owner.Pin();
	if (FLilyFrameView* const View = Widget ? Widget->GetView() : nullptr)
	{
		LilyFrame::Report(Typed.empty() ? View->Compose({}, 0, 0) : View->Text(Typed));
	}
}

void FLilyFrameInputMethod::Show() const
{
	const TSharedPtr<SLilyFrameView> Widget = Owner.Pin();
	if (FLilyFrameView* const View = bComposing && Widget ? Widget->GetView() : nullptr)
	{
		const uint32 Begin = static_cast<uint32>(LilyFrame::ToUtf8(Text.Left(SelectionBegin)).size());
		const uint32 End = static_cast<uint32>(LilyFrame::ToUtf8(Text.Left(SelectionBegin + SelectionLength)).size());
		LilyFrame::Report(View->Compose(LilyFrame::ToUtf8(Text), Begin, End));
	}
}
