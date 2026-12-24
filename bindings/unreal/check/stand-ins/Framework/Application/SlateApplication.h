// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "GenericPlatform/ITextInputMethodSystem.h"
#include "Widgets/SWindow.h"

class FSlateApplication
{
public:
	static bool IsInitialized() { return true; }
	static FSlateApplication& Get()
	{
		static FSlateApplication Application;
		return Application;
	}
	ITextInputMethodSystem* GetTextInputMethodSystem() const { return StubInputMethods; }
	TSharedPtr<SWindow> FindWidgetWindow(const TSharedRef<const SWidget>&) const { return MakeShared<SWindow>(); }

	ITextInputMethodSystem* StubInputMethods = nullptr;
};
