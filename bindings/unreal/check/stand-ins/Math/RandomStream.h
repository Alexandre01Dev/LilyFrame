// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "CoreMinimal.h"

class FRandomStream
{
public:
	explicit FRandomStream(int32 InSeed) : Seed(static_cast<uint32>(InSeed)) {}
	/** From 0 to below Max. (Not Unreal's own numbers.) */
	int32 RandHelper(int32 Max)
	{
		Seed = Seed * 196314165u + 907633515u;
		return static_cast<int32>(Seed / 65536u % static_cast<uint32>(Max));
	}

private:
	uint32 Seed;
};
