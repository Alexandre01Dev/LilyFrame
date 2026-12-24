// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "CoreMinimal.h"

#include <atomic>
#include <chrono>
#include <condition_variable>
#include <deque>
#include <mutex>

struct FUpdateTextureRegion2D
{
	FUpdateTextureRegion2D() = default;
	FUpdateTextureRegion2D(uint32 InDestX, uint32 InDestY, int32 InSrcX, int32 InSrcY, uint32 InWidth, uint32 InHeight)
		: DestX(InDestX), DestY(InDestY), SrcX(InSrcX), SrcY(InSrcY), Width(InWidth), Height(InHeight)
	{
	}

	uint32 DestX, DestY;
	int32 SrcX, SrcY;
	uint32 Width, Height;
};

namespace Stub
{
	/** The render thread: it does one command after another, each a little late. */
	class FRenderThread
	{
	public:
		~FRenderThread()
		{
			Enqueue(nullptr);
			Thread.join();
		}

		/** One that is null ends it. */
		void Enqueue(std::function<void()> Command)
		{
			const std::lock_guard Lock(Mutex);
			Commands.push_back(std::move(Command));
			Changed.notify_all();
		}

		/** Waits until all it was given is done. */
		void Flush()
		{
			std::unique_lock Lock(Mutex);
			Changed.wait(Lock, [this] { return Commands.empty(); });
		}

		std::atomic<int32> DelayInMs = 2;

	private:
		void Run()
		{
			std::unique_lock Lock(Mutex);
			for (;;)
			{
				Changed.wait(Lock, [this] { return !Commands.empty(); });
				const std::function<void()> Command = Commands.front();
				if (!Command)
				{
					return;
				}
				Lock.unlock();
				std::this_thread::sleep_for(std::chrono::milliseconds(DelayInMs));
				Command();
				Lock.lock();
				Commands.pop_front();
				Changed.notify_all();
			}
		}

		std::mutex Mutex;
		std::condition_variable Changed;
		std::deque<std::function<void()>> Commands;
		std::thread Thread = std::thread([this] { Run(); });
	};

	inline FRenderThread RenderThread;
}
