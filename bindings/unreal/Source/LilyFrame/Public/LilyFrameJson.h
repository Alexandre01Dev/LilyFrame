#pragma once

#include "CoreMinimal.h"
#include "Dom/JsonObject.h"
#include "Dom/JsonValue.h"

#include <type_traits>

/** What a page and the game give each other, as the Json module's own values. */
namespace LilyFrame
{
	inline TSharedPtr<FJsonValue> Value(const FString& Text) { return MakeShared<FJsonValueString>(Text); }
	inline TSharedPtr<FJsonValue> Value(const TCHAR* Text) { return MakeShared<FJsonValueString>(Text); }
	inline TSharedPtr<FJsonValue> Value(const TArray<TSharedPtr<FJsonValue>>& List) { return MakeShared<FJsonValueArray>(List); }
	inline TSharedPtr<FJsonValue> Value(const TSharedPtr<FJsonObject>& Object) { return MakeShared<FJsonValueObject>(Object); }
	inline TSharedPtr<FJsonValue> Value(const TSharedPtr<FJsonValue>& Given) { return Given; }

	/** A bool or a number. The Json module's numbers are doubles: a whole one is exact up to 2^53. */
	template <class T, std::enable_if_t<std::is_arithmetic_v<T>, int> = 0>
	TSharedPtr<FJsonValue> Value(T Given)
	{
		if constexpr (std::is_same_v<T, bool>)
		{
			return MakeShared<FJsonValueBoolean>(Given);
		}
		else
		{
			return MakeShared<FJsonValueNumber>(static_cast<double>(Given));
		}
	}

	/** Several of them: the arguments of a function of the page's, or a list. */
	template <class... T>
	TArray<TSharedPtr<FJsonValue>> List(const T&... Given)
	{
		TArray<TSharedPtr<FJsonValue>> Values;
		(Values.Add(Value(Given)), ...);
		return Values;
	}

	/** Null is JSON's null. */
	LILYFRAME_API FString ToJson(const TSharedPtr<FJsonValue>& Given);
	/** Null when it is not JSON. */
	LILYFRAME_API TSharedPtr<FJsonValue> FromJson(const FString& Json);
}
