// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "CoreMinimal.h"

namespace Stub
{
	/** The folder of the plugin; empty while there is none. */
	inline FString Plugin;
}

struct IPlugin
{
	FString GetBaseDir() const { return Stub::Plugin; }
};

struct IPluginManager
{
	static IPluginManager Get() { return {}; }
	TSharedPtr<IPlugin> FindPlugin(const FString&) const
	{
		if (Stub::Plugin.IsEmpty())
		{
			return nullptr;
		}
		return MakeShared<IPlugin>();
	}
};
