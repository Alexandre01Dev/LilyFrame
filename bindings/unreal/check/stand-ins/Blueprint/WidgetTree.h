// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "Components/Widget.h"

class UWidgetTree : public UObject
{
public:
	template <class T>
	T* ConstructWidget()
	{
		return NewObject<T>(this);
	}

	UWidget* RootWidget = nullptr;
};
