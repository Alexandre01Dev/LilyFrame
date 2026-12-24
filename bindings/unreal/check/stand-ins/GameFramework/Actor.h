// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "UObject/Object.h"

class UWorld;

namespace EEndPlayReason
{
	enum Type
	{
		Quit
	};
}

class AActor : public UObject
{
public:
	typedef AActor Super;

	UWorld* GetWorld() const { return StubWorld; }
	template <class T>
	T* CreateDefaultSubobject(const FName&)
	{
		return NewObject<T>(this);
	}

	void StubBegin() { BeginPlay(); }
	void StubEnd() { EndPlay(EEndPlayReason::Quit); }

	/** The world all of them are in. */
	static inline UWorld* StubWorld = nullptr;

protected:
	virtual void BeginPlay() {}
	virtual void EndPlay(const EEndPlayReason::Type) {}
};
