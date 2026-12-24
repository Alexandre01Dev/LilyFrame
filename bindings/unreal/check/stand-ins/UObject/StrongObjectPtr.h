// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "UObject/Object.h"

template <class T>
class TStrongObjectPtr
{
public:
	TStrongObjectPtr() = default;
	explicit TStrongObjectPtr(T* InObject) { Reset(InObject); }
	TStrongObjectPtr(const TStrongObjectPtr&) = delete;
	~TStrongObjectPtr() { Reset(); }

	void Reset(T* InObject = nullptr)
	{
		if (InObject)
		{
			++InObject->StubHolders;
		}
		if (Object)
		{
			--Object->StubHolders;
		}
		Object = InObject;
	}
	explicit operator bool() const { return Object != nullptr; }
	T* Get() const { return Object; }
	T* operator->() const
	{
		check(Object);
		return Object;
	}
	T& operator*() const { return *operator->(); }

private:
	T* Object = nullptr;
};
