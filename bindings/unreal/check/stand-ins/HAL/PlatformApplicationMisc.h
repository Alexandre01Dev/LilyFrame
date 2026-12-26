// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "CoreMinimal.h"

namespace Stub
{
	inline FString Clipboard;
}

struct FPlatformApplicationMisc
{
	static void ClipboardCopy(const TCHAR* Text) { Stub::Clipboard = Text; }
	static void ClipboardPaste(FString& Out) { Out = Stub::Clipboard; }
};
