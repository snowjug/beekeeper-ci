// While Beekeeper is awake, the screen's sides are the notch's liquid glass: a bead of clear glass that bends and
// softens what is behind it, with a bright lip and glints that travel round, swaying with the voices. It has no colour
// of its own.

cbuffer Rim : register(b0) {
    float time;
    float presence;
    float level;
    float live; // what is behind is known
    float2 screen;
    float thickness;
    float pad;
    float2 origin; // this side's top left on the screen
    float2 pad2;
};

Texture2D behind : register(t0);
SamplerState smoothly : register(s0);

static const float TAU = 6.2831853;

float4 vs(uint i : SV_VertexID) : SV_Position {
    return float4(float2((i << 1) & 2, i & 2) * float2(2, -2) + float2(-1, 1), 0, 1);
}

float3 look(float2 p) {
    return behind.SampleLevel(smoothly, p / screen, 0).rgb;
}

float4 ps(float4 pos : SV_Position) : SV_Target {
    float2 s = pos.xy + origin;
    float2 c = screen * 0.5;
    // Once round the screen, a quarter for each side
    float turn = atan2(s.y / screen.y - 0.5, s.x / screen.x - 0.5) / TAU;
    // Never quite still, and fuller as the voices rise
    float calm = 0.10 * sin(TAU * 3 * turn - 1.1 * time) + 0.07 * sin(TAU * 7 * turn + 1.7 * time + 2.0);
    float voice = 0.5 + 0.35 * sin(TAU * 5 * turn - 3.4 * time + 1.0) + 0.25 * sin(TAU * 11 * turn + 4.4 * time);
    float t = thickness * clamp(1.0 + calm + level * voice * 1.2, 0.6, 2.0) * presence;
    // The lip: a rounded rectangle just inside the screen's edge
    float radius = thickness * 3.0;
    float2 d = abs(s - c) - (c - t - radius);
    float outside = length(max(d, 0.0)) + min(max(d.x, d.y), 0.0) - radius; // > 0 in the glass
    float cover = saturate(outside + 0.5);
    // Just inside the lip, its shadow
    float shade = pow(saturate(1.0 + min(outside, 0.0) / (thickness * 0.8)), 2.0) * 0.22 * presence;
    if (cover <= 0.0) {
        return float4(0, 0, 0, shade);
    }
    float2 away = d.x > 0.0 && d.y > 0.0 ? normalize(d) : (d.x > d.y ? float2(1, 0) : float2(0, 1));
    away *= sign(s - c); // toward the nearest edge
    float depth = saturate(outside / max(t, 1.0)); // 0 at the lip, 1 at the screen's edge
    // The lip bends the light most, showing what is further in, squeezed
    float bend = pow(1.0 - depth, 2.5);
    float2 from = s - away * bend * thickness * 1.8;
    // Softened: sixteen looks on a spiral, so that no copies show
    float r = thickness * 0.34;
    float3 seen = 0.0;
    for (int k = 0; k < 16; k++) {
        float a = 2.39996 * k;
        seen += look(from + float2(cos(a), sin(a)) * r * sqrt((k + 0.5) / 16.0));
    }
    seen /= 16.0;
    // Light on the glass: a fine bright lip, a line at the screen's edge, glints travelling round
    float lip = exp(-pow((outside - 1.5) / 1.4, 2.0));
    float edge = exp(-pow((t - outside - 1.0) / 1.4, 2.0));
    float glint = pow(saturate(0.5 + 0.5 * sin(TAU * 2 * turn - 1.2 * time)), 10.0);
    float above = 1.0 - 0.3 * s.y / screen.y;
    float light = saturate(above * (lip * (0.45 + 0.45 * glint + 0.25 * level) + edge * 0.16 + bend * 0.08));
    // Without the screen, a faint frost and the light alone
    float3 glass = live > 0.5 ? seen * 1.03 + 0.025 : float3(1, 1, 1);
    glass = 1.0 - (1.0 - saturate(glass)) * (1.0 - light);
    float a = live > 0.5 ? 1.0 : saturate(0.12 + light);
    float4 inside = float4(glass * a, a);
    float4 shadow = float4(0, 0, 0, shade);
    // Gone altogether as it fades, corners and all
    return (inside * cover + shadow * (1.0 - cover)) * saturate(presence * 2.0);
}
