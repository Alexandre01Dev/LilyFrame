// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "Dom/JsonValue.h"

class FJsonObject
{
public:
	void SetField(const FString& Name, const TSharedPtr<FJsonValue>& Value) { StubFields.Add({ Name, Value }); }
	void SetStringField(const FString& Name, const FString& Value) { SetField(Name, MakeShared<FJsonValueString>(Value)); }
	void SetNumberField(const FString& Name, double Value) { SetField(Name, MakeShared<FJsonValueNumber>(Value)); }

	bool TryGetStringField(const FString& Name, FString& Out) const { return TryGet(Name, Out); }
	bool TryGetNumberField(const FString& Name, int32& Out) const
	{
		double Number = 0.0;
		const bool bFound = TryGet(Name, Number);
		Out = bFound ? static_cast<int32>(Number) : Out;
		return bFound;
	}
	int32 GetIntegerField(const FString& Name) const
	{
		int32 Number = 0;
		check(TryGetNumberField(Name, Number));
		return Number;
	}

	TArray<TPair<FString, TSharedPtr<FJsonValue>>> StubFields;

private:
	template <class T>
	bool TryGet(const FString& Name, T& Out) const
	{
		const auto* const Field = StubFields.FindByPredicate([&](const auto& It) { return It.Key == Name; });
		const T* const Value = Field ? std::get_if<T>(&Field->Value->StubHeld) : nullptr;
		Out = Value ? *Value : Out;
		return Value != nullptr;
	}
};
