// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "Blueprint/WidgetTree.h"

class UUserWidget : public UWidget
{
public:
	typedef UUserWidget Super;

	void Initialize()
	{
		WidgetTree = NewObject<UWidgetTree>(this);
		NativeOnInitialized();
	}
	void RemoveFromParent()
	{
		bStubRemoved = true;
		WidgetTree->RootWidget->ReleaseSlateResources(true);
	}

	UWidgetTree* WidgetTree = nullptr;
	bool bStubRemoved = false;

protected:
	virtual void NativeOnInitialized() {}
	virtual TSharedRef<SWidget> RebuildWidget() override { return WidgetTree->RootWidget->TakeWidget(); }
};
