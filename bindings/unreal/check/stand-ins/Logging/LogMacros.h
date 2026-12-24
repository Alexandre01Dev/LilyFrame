// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "Containers/UnrealString.h"

namespace ELogVerbosity
{
	enum Type
	{
		Error,
		Warning,
		Display,
		Log,
		All
	};
}

namespace Stub
{
	struct FLogCategory
	{
	};

	/** What was logged since the program began. */
	inline std::vector<std::string> Logged;

	inline void Log(const FString& Line)
	{
		check(IsInGameThread());
		Logged.push_back(Utf8(*Line));
	}
}

#define DECLARE_LOG_CATEGORY_EXTERN(Name, Default, Most) extern Stub::FLogCategory Name
#define DEFINE_LOG_CATEGORY(Name) Stub::FLogCategory Name
#define UE_LOG(Category, Verbosity, ...) (static_cast<void>(Category), static_cast<void>(ELogVerbosity::Verbosity), Stub::Log(FString::Printf(__VA_ARGS__)))

inline DEFINE_LOG_CATEGORY(LogTemp);
