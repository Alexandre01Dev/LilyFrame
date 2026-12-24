// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "CoreMinimal.h"

struct FKey
{
	FKey() = default;
	explicit FKey(const TCHAR* InName) : Name(InName) {}
	const FString& ToString() const { return Name; }
	friend bool operator==(const FKey& A, const FKey& B) { return A.Name == B.Name; }

private:
	FString Name;
};

struct EKeys
{
	static inline const FKey LeftMouseButton{ TEXT("LeftMouseButton") };
	static inline const FKey RightMouseButton{ TEXT("RightMouseButton") };
	static inline const FKey MiddleMouseButton{ TEXT("MiddleMouseButton") };
	static inline const FKey ThumbMouseButton{ TEXT("ThumbMouseButton") };
	static inline const FKey Insert{ TEXT("Insert") };
	static inline const FKey F4{ TEXT("F4") };
	static inline const FKey H{ TEXT("H") };
	static inline const FKey M{ TEXT("M") };
	static inline const FKey Q{ TEXT("Q") };
	static inline const FKey V{ TEXT("V") };
};
