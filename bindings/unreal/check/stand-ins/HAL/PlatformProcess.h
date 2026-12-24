// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "CoreMinimal.h"

#include <dlfcn.h>

struct FPlatformProcess
{
	static void* GetDllHandle(const TCHAR* File) { return dlopen(Stub::Utf8(File).c_str(), RTLD_NOW | RTLD_LOCAL); }
	static void* GetDllExport(void* Handle, const TCHAR* Name) { return dlsym(Handle, Stub::Utf8(Name).c_str()); }
	static void FreeDllHandle(void* Handle) { dlclose(Handle); }
	static const TCHAR* GetBinariesSubdirectory()
	{
#if PLATFORM_WINDOWS
		return TEXT("Win64");
#elif PLATFORM_MAC
		return TEXT("Mac");
#else
		return TEXT("Linux");
#endif
	}
};
