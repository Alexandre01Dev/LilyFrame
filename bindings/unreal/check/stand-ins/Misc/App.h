// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

struct FApp
{
	static void SetVolumeMultiplier(float Volume) { StubVolume = Volume; }

	static inline float StubVolume = 1.0f;
};
