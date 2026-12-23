// Values that stay far from the edges of floor and fract, so that both compilers can be compared.
public float3x3 turned(float angle) {
    return float3x3(cos(angle), -sin(angle), 0.0, sin(angle), cos(angle), 0.0, 0.2, 0.1, 1.0);
}

float ridge(float x) { return 1.0 - abs(sin(x)); }

public float density(float3 at, float time) {
    float total = 0.0;
    float strength = 0.5;
    for (int i = 0; i < 4; i++) {
        total += ridge(at.x * 3.0 + float(i) * 1.7 + time) * ridge(at.y * 4.0 - time) * strength;
        at = mul(turned(0.6), at) * 1.6;
        strength *= 0.5;
    }
    return saturate(total);
}

public float4 lit(float4 base, float amount, bool warm) {
    return float4(lerp(base.rgb, warm ? float3(1.0, 0.9, 0.7) : float3(0.7, 0.9, 1.0), amount), base.a);
}
