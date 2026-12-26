// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "CoreMinimal.h"

#include <memory>

// What the Header Tool reads. (It also writes Super: here a class says it, for those made from it.)
#define UCLASS(...)
#define UENUM(...)
#define UFUNCTION(...)
#define UMETA(...)
#define UPROPERTY(...)
#define USTRUCT(...)
#define GENERATED_BODY()

enum EObjectFlags
{
	RF_NoFlags = 0,
	RF_BeginDestroyed = 0x8000
};

class UObject
{
public:
	virtual ~UObject() = default;
	virtual void BeginDestroy() { Flags = RF_BeginDestroyed; }
	bool HasAnyFlags(EObjectFlags Wanted) const { return (Flags & Wanted) != 0; }
	void SaveConfig() { ++StubSaved; }

	/** The object it goes with, and how many TStrongObjectPtr hold it. */
	const UObject* StubOuter = nullptr;
	int32 StubHolders = 0;
	/** Ends with the object. */
	const std::shared_ptr<bool> StubLife = std::make_shared<bool>();
	int32 StubSaved = 0;

private:
	EObjectFlags Flags = RF_NoFlags;
};

namespace Stub
{
	inline std::vector<UObject*> Objects;

	/** The garbage collector: ends what no TStrongObjectPtr holds, nor the object it goes with. How many it ended. */
	inline int32 Collect()
	{
		const auto IsHeld = [](const UObject* Object) {
			while (Object && Object->StubHolders == 0)
			{
				Object = Object->StubOuter;
			}
			return Object != nullptr;
		};
		const auto FirstGone = std::stable_partition(Objects.begin(), Objects.end(), IsHeld);
		const std::vector<UObject*> Gone(FirstGone, Objects.end());
		Objects.erase(FirstGone, Objects.end());
		for (UObject* const Object : Gone)
		{
			Object->BeginDestroy();
			check(Object->HasAnyFlags(RF_BeginDestroyed));
		}
		for (UObject* const Object : Gone)
		{
			delete Object;
		}
		return static_cast<int32>(Gone.size());
	}
}

template <class T>
T* NewObject(UObject* Outer = nullptr)
{
	T* const Made = new T();
	Made->StubOuter = Outer;
	Stub::Objects.push_back(Made);
	return Made;
}

template <class T>
class TObjectPtr
{
public:
	TObjectPtr() = default;
	TObjectPtr(T* InObject) : Object(InObject) {}
	operator T*() const { return Object; }
	T* operator->() const
	{
		check(Object);
		return Object;
	}

private:
	T* Object = nullptr;
};
