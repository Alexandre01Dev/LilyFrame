/*
 * Stand-ins for Unreal Engine's headers: they are no part of Unreal, and no proof that Unreal does the same.
 *
 * They were written for this check from memory and the public documentation (UE 5.3): enough to compile the plugin and its examples where
 * there is no engine, and to run the plugin's own logic (../plugin.cpp). Each file has the name of Unreal's it stands for, and holds what
 * the plugin uses of it. What Unreal does not have, for the check to set and to look at, is called Stub. The README lists what to look at
 * first in a real Unreal.
 */
#pragma once

#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <initializer_list>
#include <optional>
#include <thread>
#include <type_traits>
#include <vector>

typedef std::uint8_t uint8;
typedef std::int32_t int32;
typedef std::uint32_t uint32;
typedef long long int64;
typedef unsigned long long uint64;
typedef char ANSICHAR;
typedef char16_t TCHAR;

#define LILYFRAME_API
#define TEXT_PASTE(Text) u##Text
#define TEXT(Text) TEXT_PASTE(Text)

#define check(Condition) \
	do \
	{ \
		if (!(Condition)) \
		{ \
			std::printf("%s:%d: check(%s) failed\n", __FILE__, __LINE__, #Condition); \
			std::abort(); \
		} \
	} while (false)

enum
{
	INDEX_NONE = -1
};

namespace Stub
{
	inline const std::thread::id GameThread = std::this_thread::get_id();
}

inline bool IsInGameThread()
{
	return std::this_thread::get_id() == Stub::GameThread;
}

template <class T>
std::remove_reference_t<T>&& MoveTemp(T&& Value)
{
	static_assert(std::is_lvalue_reference_v<T> && !std::is_const_v<std::remove_reference_t<T>>);
	return static_cast<std::remove_reference_t<T>&&>(Value);
}

template <class T>
class TArray : private std::vector<T>
{
	using Super = std::vector<T>;

public:
	TArray() = default;
	TArray(std::initializer_list<T> Items) : Super(Items) {}

	using Super::begin;
	using Super::end;
	int32 Num() const { return static_cast<int32>(Super::size()); }
	bool IsEmpty() const { return Super::empty(); }

	const T& operator[](int32 Index) const
	{
		check(Index >= 0 && Index < Num());
		return Super::operator[](Index);
	}

	int32 Add(const T& Item)
	{
		Super::push_back(Item);
		return Num() - 1;
	}

	template <class FPredicate>
	int32 RemoveAll(FPredicate Predicate)
	{
		return static_cast<int32>(std::erase_if(static_cast<Super&>(*this), Predicate));
	}

	template <class FPredicate>
	const T* FindByPredicate(FPredicate Predicate) const
	{
		const auto Found = std::find_if(begin(), end(), Predicate);
		return Found == end() ? nullptr : &*Found;
	}

	template <class FPredicate>
	T* FindByPredicate(FPredicate Predicate)
	{
		return const_cast<T*>(const_cast<const TArray&>(*this).FindByPredicate(Predicate));
	}
};

template <class KeyType, class ValueType>
struct TPair
{
	KeyType Key;
	ValueType Value;
};

template <class KeyType, class ValueType>
class TMap
{
public:
	TMap(std::initializer_list<TPair<KeyType, ValueType>> InPairs) : Pairs(InPairs) {}

	const ValueType* Find(const KeyType& Key) const
	{
		const auto* const Pair = Pairs.FindByPredicate([&](const auto& It) { return It.Key == Key; });
		return Pair ? &Pair->Value : nullptr;
	}

private:
	TArray<TPair<KeyType, ValueType>> Pairs;
};

template <class T>
class TOptional
{
public:
	TOptional& operator=(const T& Value)
	{
		Held = Value;
		return *this;
	}
	bool IsSet() const { return Held.has_value(); }
	void Reset() { Held.reset(); }
	const T& GetValue() const
	{
		check(IsSet());
		return *Held;
	}

private:
	std::optional<T> Held;
};

template <class T>
class TGuardValue
{
public:
	TGuardValue(T& InPlace, const T& Value) : Place(InPlace), Old(InPlace) { Place = Value; }
	TGuardValue(const TGuardValue&) = delete;
	~TGuardValue() { Place = Old; }

private:
	T& Place;
	const T Old;
};

struct FMath
{
	static int32 CeilToInt(float Value) { return static_cast<int32>(std::ceil(Value)); }
	static float Pow(float Base, float Power) { return std::pow(Base, Power); }

	template <class T>
	static T Min(T A, T B) { return std::min(A, B); }
	template <class T>
	static T Max(T A, T B) { return std::max(A, B); }
	template <class T>
	static T Clamp(T Value, T Least, T Most) { return std::clamp(Value, Least, Most); }
};

namespace Stub
{
	template <class T>
	struct TVector2
	{
		TVector2() : TVector2(0, 0) {}
		TVector2(T InX, T InY) : X(InX), Y(InY) {}
		/** Between a vector of floats and one of doubles: only when it is asked for. */
		template <class TOther, std::enable_if_t<!std::is_same_v<T, TOther>, int> = 0>
		explicit TVector2(const TVector2<TOther>& Other) : TVector2(static_cast<T>(Other.X), static_cast<T>(Other.Y)) {}

		TVector2 operator*(T Scale) const { return { X * Scale, Y * Scale }; }
		TVector2 operator/(T Scale) const { return { X / Scale, Y / Scale }; }
		TVector2 operator+(const TVector2& Other) const { return { X + Other.X, Y + Other.Y }; }
		TVector2 operator-(const TVector2& Other) const { return { X - Other.X, Y - Other.Y }; }

		static const TVector2 ZeroVector;

		T X, Y;
	};

	template <class T>
	inline const TVector2<T> TVector2<T>::ZeroVector;
}

typedef Stub::TVector2<double> FVector2D;
typedef Stub::TVector2<float> FVector2f;

struct FLinearColor
{
	FLinearColor(float InR, float InG, float InB, float InA) : R(InR), G(InG), B(InB), A(InA) {}

	float R, G, B, A;
};

#include "Containers/UnrealString.h"
#include "Delegates/Delegate.h"
#include "Logging/LogMacros.h"
#include "Templates/Function.h"
#include "Templates/SharedPointer.h"
#include "UObject/Object.h"
