#pragma once

#include "CoreMinimal.h"
#include "GenericPlatform/ITextInputMethodSystem.h"

class SLilyFrameView;

/**
 * What the system's input method reads and writes as it composes: the text being composed and nothing of the page's own, as
 * Unreal's web browser does. The page shows it at its caret, and gets it as typed text at the end.
 */
class FLilyFrameInputMethod final : public ITextInputMethodContext
{
public:
	explicit FLilyFrameInputMethod(const TSharedRef<SLilyFrameView>& InOwner);

	virtual bool IsComposing() override;
	virtual bool IsReadOnly() override;
	virtual uint32 GetTextLength() override;
	virtual void GetSelectionRange(uint32& BeginIndex, uint32& Length, ECaretPosition& CaretPosition) override;
	virtual void SetSelectionRange(const uint32 BeginIndex, const uint32 Length, const ECaretPosition CaretPosition) override;
	virtual void GetTextInRange(const uint32 BeginIndex, const uint32 Length, FString& OutString) override;
	virtual void SetTextInRange(const uint32 BeginIndex, const uint32 Length, const FString& InString) override;
	virtual int32 GetCharacterIndexFromPoint(const FVector2D& Point) override;
	virtual bool GetTextBounds(const uint32 BeginIndex, const uint32 Length, FVector2D& Position, FVector2D& Size) override;
	virtual void GetScreenBounds(FVector2D& Position, FVector2D& Size) override;
	virtual TSharedPtr<FGenericWindow> GetWindow() override;
	virtual void BeginComposition() override;
	virtual void UpdateCompositionRange(const int32 InBeginIndex, const uint32 InLength) override;
	virtual void EndComposition() override;

private:
	void Show() const;

	TWeakPtr<SLilyFrameView> Owner;
	FString Text;
	uint32 SelectionBegin = 0;
	uint32 SelectionLength = 0;
	ECaretPosition SelectionCaret = ECaretPosition::Ending;
	bool bComposing = false;
};
