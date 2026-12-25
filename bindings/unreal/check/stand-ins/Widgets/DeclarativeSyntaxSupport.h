// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "CoreMinimal.h"

#define SLATE_BEGIN_ARGS(Widget) \
	struct FArguments \
	{ \
		FArguments()
#define SLATE_ARGUMENT(Type, Name) \
	Type _##Name; \
	FArguments& Name(const Type& Value) \
	{ \
		_##Name = Value; \
		return *this; \
	}
#define SLATE_END_ARGS() \
	};

namespace Stub
{
	/** Makes the widget with the arguments that stand after it. */
	template <class SWidgetType>
	struct TNew
	{
		TSharedRef<SWidgetType> operator<<=(const typename SWidgetType::FArguments& Arguments) const
		{
			const TSharedRef<SWidgetType> Widget = MakeShared<SWidgetType>();
			Widget->Construct(Arguments);
			return Widget;
		}
	};
}
#define SNew(Widget) Stub::TNew<Widget>() <<= Widget::FArguments()
