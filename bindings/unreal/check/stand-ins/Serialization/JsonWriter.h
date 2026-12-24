// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "CoreMinimal.h"

template <class CharType, class PrintPolicy>
struct TJsonWriter
{
	FString* const StubOut;
};

template <class CharType, class PrintPolicy>
struct TJsonWriterFactory
{
	static TSharedRef<TJsonWriter<CharType, PrintPolicy>> Create(FString* Out)
	{
		return MakeShared<TJsonWriter<CharType, PrintPolicy>>(TJsonWriter<CharType, PrintPolicy>{ Out });
	}
};
