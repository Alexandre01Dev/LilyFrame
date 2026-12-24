#include "UnityCG.cginc"

// A page's colours are sRGB, premultiplied by alpha as they are stored, in a texture that Unity does not decode. In a
// project in linear light each is decoded without its alpha, which then goes back on it: the blending is linear there.
float4 PageColor(float4 stored)
{
#ifndef UNITY_COLORSPACE_GAMMA
    float3 plain = stored.rgb / max(stored.a, 1.0 / 255.0);
    plain.r = GammaToLinearSpaceExact(plain.r);
    plain.g = GammaToLinearSpaceExact(plain.g);
    plain.b = GammaToLinearSpaceExact(plain.b);
    stored.rgb = plain * stored.a;
#endif
    return stored;
}
