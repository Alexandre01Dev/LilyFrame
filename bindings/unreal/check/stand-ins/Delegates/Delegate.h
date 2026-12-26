// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "Templates/Function.h"
#include "Templates/SharedPointer.h"
#include "UObject/Object.h"

template <class FSignature>
class TDelegate;

template <class TResult, class... TArguments>
class TDelegate<TResult(TArguments...)>
{
public:
	template <class FFunctor>
	static TDelegate CreateLambda(FFunctor Functor)
	{
		return TDelegate(Functor, [] { return true; });
	}

	template <class T>
	static TDelegate CreateSP(T* Owner, TResult (T::*Method)(TArguments...))
	{
		const TWeakPtr<T> Weak = T::SharedThis(Owner);
		return TDelegate(
			[Weak, Method](TArguments... Arguments) {
				// (It is held as long as it runs.)
				const TSharedPtr<T> Held = Weak.Pin();
				return ((*Held).*Method)(Arguments...);
			},
			[Weak] { return Weak.IsValid(); });
	}

	template <class FFunctor>
	static TDelegate CreateWeakLambda(const UObject* Owner, FFunctor Functor)
	{
		return TDelegate(Functor, [Life = std::weak_ptr<bool>(Owner->StubLife)] { return !Life.expired(); });
	}

	bool IsBound() const { return IsLive(); }
	TResult Execute(TArguments... Arguments) const
	{
		check(IsBound());
		return Function(Arguments...);
	}

private:
	TDelegate(TFunction<TResult(TArguments...)> InFunction, TFunction<bool()> InIsLive) : Function(InFunction), IsLive(InIsLive) {}

	TFunction<TResult(TArguments...)> Function;
	TFunction<bool()> IsLive;
};

template <class FSignature>
class TMulticastDelegate;

template <class... TArguments>
class TMulticastDelegate<void(TArguments...)>
{
	using FOne = TDelegate<void(TArguments...)>;

public:
	template <class FFunctor>
	void AddLambda(FFunctor Functor)
	{
		Add(FOne::CreateLambda(Functor), nullptr);
	}
	template <class FFunctor>
	void AddWeakLambda(const UObject* Owner, FFunctor Functor)
	{
		Add(FOne::CreateWeakLambda(Owner, Functor), Owner);
	}
	template <class T>
	void AddUObject(T* Owner, void (T::*Method)(TArguments...))
	{
		AddWeakLambda(Owner, [Owner, Method](TArguments... Arguments) { (Owner->*Method)(Arguments...); });
	}
	template <class T>
	void AddSP(T* Owner, void (T::*Method)(TArguments...))
	{
		Add(FOne::CreateSP(Owner, Method), Owner);
	}

	void RemoveAll(const void* Owner)
	{
		std::erase_if(Bindings, [Owner](const auto& Binding) { return Binding->Owner == Owner && (Binding->bGone = true); });
	}
	void Clear()
	{
		for (const auto& Binding : Bindings)
		{
			Binding->bGone = true;
		}
		Bindings.clear();
	}

	bool IsBound() const
	{
		return std::any_of(Bindings.begin(), Bindings.end(), [](const auto& Binding) { return Binding->Delegate.IsBound(); });
	}
	/** The last added is the first told. One that is taken out meanwhile is not told any more, one that is added not yet. */
	void Broadcast(TArguments... Arguments) const
	{
		const auto Now = Bindings;
		for (auto Binding = Now.rbegin(); Binding != Now.rend(); ++Binding)
		{
			if (!(*Binding)->bGone && (*Binding)->Delegate.IsBound())
			{
				(*Binding)->Delegate.Execute(Arguments...);
			}
		}
	}

private:
	struct FBinding
	{
		FOne Delegate;
		const void* Owner;
		bool bGone;
	};
	void Add(const FOne& Delegate, const void* Owner) { Bindings.push_back(std::make_shared<FBinding>(FBinding{ Delegate, Owner, false })); }

	std::vector<std::shared_ptr<FBinding>> Bindings;
};

typedef TMulticastDelegate<void()> FSimpleMulticastDelegate;
#define DECLARE_MULTICAST_DELEGATE_OneParam(Name, A) typedef TMulticastDelegate<void(A)> Name
#define DECLARE_MULTICAST_DELEGATE_TwoParams(Name, A, B) typedef TMulticastDelegate<void(A, B)> Name
#define DECLARE_MULTICAST_DELEGATE_ThreeParams(Name, A, B, C) typedef TMulticastDelegate<void(A, B, C)> Name

namespace Stub
{
	/** What a Blueprint binds: it takes the functions of an object alone, and the check's own by StubAll. */
	template <class... TArguments>
	struct TDynamicDelegate
	{
		bool IsBound() const { return StubAll.IsBound(); }
		void Broadcast(TArguments... Arguments) const { StubAll.Broadcast(Arguments...); }

		TMulticastDelegate<void(TArguments...)> StubAll;
	};
}

#define DECLARE_DYNAMIC_MULTICAST_DELEGATE_OneParam(Name, A, NameA) typedef Stub::TDynamicDelegate<A> Name
#define DECLARE_DYNAMIC_MULTICAST_DELEGATE_TwoParams(Name, A, NameA, B, NameB) typedef Stub::TDynamicDelegate<A, B> Name
#define DECLARE_DYNAMIC_MULTICAST_DELEGATE_ThreeParams(Name, A, NameA, B, NameB, C, NameC) typedef Stub::TDynamicDelegate<A, B, C> Name
#define AddDynamic(Object, Method) StubAll.AddUObject(Object, Method)
