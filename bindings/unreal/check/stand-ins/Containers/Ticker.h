// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "CoreMinimal.h"

#include <mutex>

typedef TDelegate<bool(float)> FTickerDelegate;

class FTSTicker
{
	struct FElement
	{
		FTickerDelegate Delegate;
		float Delay;
		float Left;
		bool bGone;
	};

public:
	typedef std::weak_ptr<FElement> FDelegateHandle;

	static FTSTicker& GetCoreTicker()
	{
		static FTSTicker Ticker;
		return Ticker;
	}

	/** From any thread. */
	FDelegateHandle AddTicker(const FTickerDelegate& Delegate, float Delay = 0.0f)
	{
		const auto Element = std::make_shared<FElement>(FElement{ Delegate, Delay, Delay, false });
		const std::lock_guard Lock(Mutex);
		Added.push_back(Element);
		return Element;
	}

	static void RemoveTicker(FDelegateHandle Handle)
	{
		if (const std::shared_ptr<FElement> Element = Handle.lock())
		{
			Element->bGone = true;
		}
	}

	/** One frame. What is added meanwhile waits for the next. */
	void Tick(float DeltaTime)
	{
		{
			const std::lock_guard Lock(Mutex);
			Elements.insert(Elements.end(), Added.begin(), Added.end());
			Added.clear();
		}
		for (const std::shared_ptr<FElement>& Element : Elements)
		{
			Element->Left -= DeltaTime;
			if (Element->bGone || Element->Left > 0.0f)
			{
				continue;
			}
			++StubFired;
			Element->Left = Element->Delay;
			if (!Element->Delegate.IsBound() || !Element->Delegate.Execute(DeltaTime))
			{
				Element->bGone = true;
			}
		}
		std::erase_if(Elements, [](const std::shared_ptr<FElement>& Element) { return Element->bGone; });
	}

	/** How often a delegate was called. */
	int32 StubFired = 0;

private:
	std::mutex Mutex;
	std::vector<std::shared_ptr<FElement>> Added;
	std::vector<std::shared_ptr<FElement>> Elements;
};
