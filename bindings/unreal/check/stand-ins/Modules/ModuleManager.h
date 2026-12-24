// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

class IModuleInterface
{
public:
	virtual ~IModuleInterface() = default;
	virtual void ShutdownModule() {}
};

#define IMPLEMENT_MODULE(FModule, Name) \
	IModuleInterface& Stub##Name##Module() \
	{ \
		static FModule Module; \
		return Module; \
	}
