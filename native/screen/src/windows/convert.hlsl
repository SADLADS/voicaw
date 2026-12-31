// A picture made smaller, and into brightness and colour. Each pixel is the middle of a part of the picture:
// four looks, each between four of its pixels, are enough for a third of the size, which is 4K as 720p.

Texture2D picture : register(t0);
SamplerState between : register(s0);

cbuffer About : register(b0) {
    // How much of the texture is the picture.
    float2 used;
    // A quarter of a pixel of what's drawn, brightness's.
    float2 quarter;
    // 1 if it's light itself, as games draw for screens with more of it, and not yet as a screen takes it.
    float is_light;
    float3 nothing;
};

struct Corner {
    float4 at : SV_Position;
    float2 from : TEXCOORD;
};

// One triangle that covers it all.
Corner corner(uint number : SV_VertexID) {
    Corner corner;
    float2 at = float2((number << 1) & 2, number & 2);
    corner.at = float4(at * float2(2, -2) + float2(-1, 1), 0, 1);
    corner.from = at;
    return corner;
}

// As a usual screen takes it, sRGB: what's brighter than that has is its brightest.
float3 shown(float3 light) {
    light = saturate(light);
    return light <= 0.0031308 ? light * 12.92 : 1.055 * pow(light, 1 / 2.4) - 0.055;
}

float3 look(float2 from, float2 apart) {
    // Not beyond the edge, where the texture can have what was there before.
    float2 size;
    picture.GetDimensions(size.x, size.y);
    float2 last = used - 0.5 / size;
    float3 all = 0;
    all += picture.Sample(between, min((from + apart * float2(-1, -1)) * used, last)).rgb;
    all += picture.Sample(between, min((from + apart * float2(1, -1)) * used, last)).rgb;
    all += picture.Sample(between, min((from + apart * float2(-1, 1)) * used, last)).rgb;
    all += picture.Sample(between, min((from + apart * float2(1, 1)) * used, last)).rgb;
    return is_light ? shown(all / 4) : all / 4;
}

float brightness(Corner corner) : SV_Target {
    return 16 / 255.0 + dot(look(corner.from, quarter), float3(65.481, 128.553, 24.966)) / 255;
}

// Each is for two by two of brightness's.
float2 colour(Corner corner) : SV_Target {
    float3 seen = look(corner.from, quarter * 2);
    return 128 / 255.0 + float2(
        dot(seen, float3(-37.797, -74.203, 112)),
        dot(seen, float3(112, -93.786, -18.214))
    ) / 255;
}
