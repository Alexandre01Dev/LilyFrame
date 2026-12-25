// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "CoreMinimal.h"

#include <cstddef>
#include <memory>
#include <utility>

template <class T>
class TSharedRef
{
public:
	explicit TSharedRef(std::shared_ptr<T> InHeld) : StubHeld(std::move(InHeld)) { check(StubHeld); }
	template <class TOther, std::enable_if_t<std::is_convertible_v<TOther*, T*>, int> = 0>
	TSharedRef(const TSharedRef<TOther>& Other) : StubHeld(Other.StubHeld) {}

	T& Get() const { return *StubHeld; }
	T& operator*() const { return *StubHeld; }
	T* operator->() const { return StubHeld.get(); }

	std::shared_ptr<T> StubHeld;
};

template <class T>
class TSharedPtr
{
public:
	TSharedPtr(std::nullptr_t = nullptr) {}
	template <class TOther, std::enable_if_t<std::is_convertible_v<TOther*, T*>, int> = 0>
	TSharedPtr(const TSharedPtr<TOther>& Other) : StubHeld(Other.StubHeld) {}
	template <class TOther, std::enable_if_t<std::is_convertible_v<TOther*, T*>, int> = 0>
	TSharedPtr(const TSharedRef<TOther>& Other) : StubHeld(Other.StubHeld) {}

	explicit operator bool() const { return StubHeld != nullptr; }
	bool IsValid() const { return StubHeld != nullptr; }
	T* Get() const { return StubHeld.get(); }
	T& operator*() const { return *operator->(); }
	T* operator->() const
	{
		check(StubHeld);
		return StubHeld.get();
	}
	TSharedRef<T> ToSharedRef() const { return TSharedRef<T>(StubHeld); }
	void Reset() { StubHeld.reset(); }

	std::shared_ptr<T> StubHeld;
};

template <class T>
class TWeakPtr
{
public:
	TWeakPtr() = default;
	TWeakPtr(const TSharedRef<T>& Other) : StubHeld(Other.StubHeld) {}

	bool IsValid() const { return !StubHeld.expired(); }
	TSharedPtr<T> Pin() const
	{
		TSharedPtr<T> Pinned;
		Pinned.StubHeld = StubHeld.lock();
		return Pinned;
	}
	void Reset() { StubHeld.reset(); }

private:
	std::weak_ptr<T> StubHeld;
};

template <class T>
class TSharedFromThis : public std::enable_shared_from_this<T>
{
public:
	TSharedRef<T> AsShared() { return TSharedRef<T>(this->shared_from_this()); }
	template <class TOther>
	static TSharedRef<TOther> SharedThis(TOther* This)
	{
		return TSharedRef<TOther>(std::static_pointer_cast<TOther>(This->shared_from_this()));
	}
};

template <class T, class... TArguments>
TSharedRef<T> MakeShared(TArguments&&... Arguments)
{
	return TSharedRef<T>(std::make_shared<T>(std::forward<TArguments>(Arguments)...));
}

template <class T, class TOther>
TSharedRef<T> StaticCastSharedRef(const TSharedRef<TOther>& Other)
{
	return TSharedRef<T>(std::static_pointer_cast<T>(Other.StubHeld));
}
