// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "CoreMinimal.h"

#include <variant>

class FJsonObject;

class FJsonValue
{
public:
	typedef TArray<TSharedPtr<FJsonValue>> FArray;

	double AsNumber() const { return As<double>(TEXT("a number")); }
	FString AsString() const { return As<FString>(TEXT("a text")); }
	const FArray& AsArray() const { return As<FArray>(TEXT("an array")); }
	const TSharedPtr<FJsonObject>& AsObject() const { return As<TSharedPtr<FJsonObject>>(TEXT("an object")); }
	bool TryGetObject(const TSharedPtr<FJsonObject>*& Out) const
	{
		Out = std::get_if<TSharedPtr<FJsonObject>>(&StubHeld);
		return Out != nullptr;
	}

	/** (The first is JSON's null.) */
	const std::variant<std::monostate, double, FString, bool, FArray, TSharedPtr<FJsonObject>> StubHeld;

protected:
	FJsonValue() = default;
	template <class T>
	explicit FJsonValue(const T& Value) : StubHeld(Value) {}

private:
	template <class T>
	const T& As(const TCHAR* Name) const
	{
		static const T Nothing = T();
		const T* const Value = std::get_if<T>(&StubHeld);
		if (!Value)
		{
			UE_LOG(LogTemp, Error, TEXT("A JSON value is not %s"), Name);
		}
		return Value ? *Value : Nothing;
	}
};

struct FJsonValueNull : FJsonValue
{
};

struct FJsonValueNumber : FJsonValue
{
	explicit FJsonValueNumber(double Value) : FJsonValue(Value) {}
};

struct FJsonValueString : FJsonValue
{
	explicit FJsonValueString(const FString& Value) : FJsonValue(Value) {}
};

struct FJsonValueBoolean : FJsonValue
{
	explicit FJsonValueBoolean(bool bValue) : FJsonValue(bValue) {}
};

struct FJsonValueArray : FJsonValue
{
	explicit FJsonValueArray(const FArray& Values) : FJsonValue(Values) {}
};

struct FJsonValueObject : FJsonValue
{
	explicit FJsonValueObject(const TSharedPtr<FJsonObject>& Value) : FJsonValue(Value) {}
};
