// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "CoreMinimal.h"

class FGenericWindow
{
};

class ITextInputMethodContext
{
public:
	enum class ECaretPosition
	{
		Beginning,
		Ending
	};

	virtual ~ITextInputMethodContext() = default;
	virtual bool IsComposing() = 0;
	virtual bool IsReadOnly() = 0;
	virtual uint32 GetTextLength() = 0;
	virtual void GetSelectionRange(uint32& BeginIndex, uint32& Length, ECaretPosition& CaretPosition) = 0;
	virtual void SetSelectionRange(const uint32 BeginIndex, const uint32 Length, const ECaretPosition CaretPosition) = 0;
	virtual void GetTextInRange(const uint32 BeginIndex, const uint32 Length, FString& OutString) = 0;
	virtual void SetTextInRange(const uint32 BeginIndex, const uint32 Length, const FString& InString) = 0;
	virtual int32 GetCharacterIndexFromPoint(const FVector2D& Point) = 0;
	virtual bool GetTextBounds(const uint32 BeginIndex, const uint32 Length, FVector2D& Position, FVector2D& Size) = 0;
	virtual void GetScreenBounds(FVector2D& Position, FVector2D& Size) = 0;
	virtual TSharedPtr<FGenericWindow> GetWindow() = 0;
	virtual void BeginComposition() = 0;
	virtual void UpdateCompositionRange(const int32 InBeginIndex, const uint32 InLength) = 0;
	virtual void EndComposition() = 0;
};

class ITextInputMethodChangeNotifier
{
public:
	enum class ELayoutChangeType
	{
		Changed
	};

	virtual ~ITextInputMethodChangeNotifier() = default;
	virtual void NotifyLayoutChanged(const ELayoutChangeType ChangeType) = 0;
	virtual void CancelComposition() = 0;
};

class ITextInputMethodSystem
{
public:
	virtual ~ITextInputMethodSystem() = default;
	virtual TSharedPtr<ITextInputMethodChangeNotifier> RegisterContext(const TSharedRef<ITextInputMethodContext>& Context) = 0;
	virtual void UnregisterContext(const TSharedRef<ITextInputMethodContext>& Context) = 0;
	virtual void ActivateContext(const TSharedRef<ITextInputMethodContext>& Context) = 0;
	virtual void DeactivateContext(const TSharedRef<ITextInputMethodContext>& Context) = 0;
	virtual bool IsActiveContext(const TSharedRef<ITextInputMethodContext>& Context) const = 0;
};
