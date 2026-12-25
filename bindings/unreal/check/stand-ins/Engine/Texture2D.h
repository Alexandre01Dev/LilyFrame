// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "RHI.h"

#include <cstring>

enum EPixelFormat : uint8
{
	PF_B8G8R8A8
};

enum TextureGroup
{
	TEXTUREGROUP_World,
	TEXTUREGROUP_UI
};

class FTextureResource
{
public:
	const uint32 StubWidth;
	/** (Not zeros at first: what nobody gave is to be seen.) */
	std::vector<uint8> StubPixels;
};

namespace Stub
{
	/** False in a process that draws nothing, a server's: its textures have no resource. */
	inline bool bDraws = true;
}

class UTexture2D : public UObject
{
public:
	static UTexture2D* CreateTransient(int32 InWidth, int32 InHeight, EPixelFormat)
	{
		check(IsInGameThread());
		UTexture2D* const Texture = NewObject<UTexture2D>();
		Texture->Width = InWidth;
		Texture->Height = InHeight;
		return Texture;
	}

	int32 GetSizeX() const { return Width; }
	int32 GetSizeY() const { return Height; }
	FTextureResource* GetResource() const { return Resource.get(); }
	void UpdateResource()
	{
		if (Stub::bDraws)
		{
			Resource.reset(new FTextureResource{ static_cast<uint32>(Width), std::vector<uint8>(size_t(Width) * size_t(Height) * 4, 0xCD) });
		}
	}

	/** The render thread copies the pixels, later, and then calls DataCleanupFunc. */
	void UpdateTextureRegions(int32 MipIndex, uint32 NumRegions, const FUpdateTextureRegion2D* Regions, uint32 SrcPitch, uint32 SrcBpp,
		uint8* SrcData, TFunction<void(uint8*, const FUpdateTextureRegion2D*)> DataCleanupFunc)
	{
		check(IsInGameThread() && Resource && MipIndex == 0 && SrcBpp == 4);
		Stub::RenderThread.Enqueue([=, Target = Resource] {
			for (uint32 Index = 0; Index < NumRegions; ++Index)
			{
				const FUpdateTextureRegion2D& Region = Regions[Index];
				for (uint32 Row = 0; Row < Region.Height; ++Row)
				{
					const size_t To = (size_t(Region.DestY + Row) * Target->StubWidth + Region.DestX) * 4;
					const size_t From = size_t(Region.SrcY + Row) * SrcPitch + size_t(Region.SrcX) * 4;
					const size_t Bytes = size_t(Region.Width) * 4;
					check(Region.DestX + Region.Width <= Target->StubWidth && To + Bytes <= Target->StubPixels.size());
					std::memcpy(&Target->StubPixels[To], SrcData + From, Bytes);
				}
			}
			DataCleanupFunc(SrcData, Regions);
		});
	}

	bool SRGB = false;
	bool NeverStream = false;
	TextureGroup LODGroup = TEXTUREGROUP_World;

private:
	int32 Width = 0;
	int32 Height = 0;
	std::shared_ptr<FTextureResource> Resource;
};
