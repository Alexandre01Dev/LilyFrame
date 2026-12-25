// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "Widgets/SWidget.h"

class UWidget : public UObject
{
public:
	typedef UWidget Super;

	TSharedRef<SWidget> TakeWidget()
	{
		const TSharedPtr<SWidget> Taken = Widget.Pin();
		const TSharedRef<SWidget> Now = Taken ? Taken.ToSharedRef() : RebuildWidget();
		Widget = Now;
		return Now;
	}
	virtual void ReleaseSlateResources(bool) { Widget.Reset(); }
	virtual const FText GetPaletteCategory() { return {}; }
	bool IsDesignTime() const { return bStubDesigned; }

	bool bStubDesigned = false;

protected:
	virtual TSharedRef<SWidget> RebuildWidget() = 0;

private:
	TWeakPtr<SWidget> Widget;
};
