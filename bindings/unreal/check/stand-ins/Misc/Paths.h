// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "CoreMinimal.h"

#include <filesystem>

namespace Stub
{
	/** The folder of the project. */
	inline FString Project;
}

class FPaths
{
	typedef std::filesystem::path FPath;

public:
	template <class... T>
	static FString Combine(const T&... Parts)
	{
		return (FPath() / ... / FPath(*FString(Parts))).u16string().c_str();
	}
	static FString ConvertRelativePathToFull(const FString& Path) { return std::filesystem::absolute(*Path).lexically_normal().u16string().c_str(); }
	static FString ConvertRelativePathToFull(const FString& Base, const FString& Path) { return ConvertRelativePathToFull(Combine(Base, Path)); }
	static bool FileExists(const FString& Path) { return std::filesystem::is_regular_file(*Path); }
	static FString ProjectContentDir() { return Combine(Stub::Project, TEXT("Content/")); }
	static FString ProjectSavedDir() { return Combine(Stub::Project, TEXT("Saved/")); }
};
