// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "Widgets/SWidget.h"

class UGameViewportClient : public UObject
{
public:
	void AddViewportWidgetContent(const TSharedRef<SWidget>& Widget) { StubWidgets.push_back(Widget); }
	void RemoveViewportWidgetContent(const TSharedRef<SWidget>& Widget)
	{
		std::erase_if(StubWidgets, [&](const TSharedRef<SWidget>& It) { return &It.Get() == &Widget.Get(); });
	}

	std::vector<TSharedRef<SWidget>> StubWidgets;
};
