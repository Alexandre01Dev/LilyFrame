// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "CoreMinimal.h"

struct FPlatformMisc
{
	static FString GetEnvironmentVariable(const TCHAR* Name)
	{
		const char* const Value = std::getenv(Stub::Utf8(Name).c_str());
		return ANSI_TO_TCHAR(Value ? Value : "");
	}
};
