// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "GenericPlatform/ITextInputMethodSystem.h"
#include "Widgets/SWidget.h"

class SWindow : public SWidget
{
public:
	TSharedPtr<FGenericWindow> GetNativeWindow() const { return MakeShared<FGenericWindow>(); }
};
