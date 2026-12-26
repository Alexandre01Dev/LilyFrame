// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "CoreMinimal.h"

template <class CharType>
struct TJsonReader
{
	const FString StubJson;
};

template <class CharType>
struct TJsonReaderFactory
{
	static TSharedRef<TJsonReader<CharType>> Create(const FString& Json) { return MakeShared<TJsonReader<CharType>>(TJsonReader<CharType>{ Json }); }
};
