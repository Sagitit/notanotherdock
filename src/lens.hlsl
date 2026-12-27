// Liquid glass's lens (see lens.rs): one piece of glass at rest, drawn from the picture of the
// screen behind it. Its edge is the rounded bevel of a thick slab: the light there is bent, so the
// rim shows what lies just outside the glass, squeezed together, and lines behind it turn sharply.
// The middle is a soft frost of what is straight behind.

Texture2D sharp : register(t0);
Texture2D soft : register(t1);
SamplerState smooth_ : register(s0);

cbuffer Piece : register(b0)
{
    // Copy passes: what part of the source to read (offset, scale, in texture coordinates), and
    // the step between two neighbours along the blur, with its spread (sigma) in them.
    float4 take;
    float4 step_;
    // The lens: the glass in the picture drawn (left, top, width, height, px).
    float4 glass;
    // Where the drawn picture's (0, 0) lies in the sharp copy (px), and one px of each copy in
    // texture coordinates.
    float4 origin;
    float4 texel;   // sharp (x, y), soft (z, w)
    // Corner radius, width of the bevel, how far it bends, the display's scale.
    float4 shape;
    // Colour boost, how much bright ground is dimmed (dark glass), how much white is mixed in
    // (light glass), glow along the lit edge.
    float4 tone;
    // Shadow strength, shadow reach (px), shadow drop (px), and how much of a rim-only piece's
    // edge shows (0: the whole piece is drawn).
    float4 shade;
    // How much of the sharp picture shows at the very edge, how much in the middle, whether the
    // window shows it flipped left to right, and whether only the rim is drawn.
    float4 clear;
};

struct Screen { float4 pos : SV_Position; float2 uv : TEXCOORD0; };

Screen vs(uint id : SV_VertexID)
{
    Screen o;
    o.uv = float2((id << 1) & 2, id & 2);
    o.pos = float4(o.uv * float2(2, -2) + float2(-1, 1), 0, 1);
    return o;
}

// Half size: each new pixel is the average of the four it covers.
float4 down(Screen i) : SV_Target
{
    float2 at = take.xy + i.pos.xy * take.zw;
    float2 d = take.zw * 0.25;
    float2 last = step_.xy;
    return (sharp.SampleLevel(smooth_, min(at + float2(-d.x, -d.y), last), 0) + sharp.SampleLevel(smooth_, min(at + float2(d.x, -d.y), last), 0) +
            sharp.SampleLevel(smooth_, min(at + float2(-d.x, d.y), last), 0) + sharp.SampleLevel(smooth_, min(at + float2(d.x, d.y), last), 0)) * 0.25;
}

// One direction of a Gaussian blur.
float4 blur(Screen i) : SV_Target
{
    float2 at = i.pos.xy * take.zw;
    float sigma = max(step_.z, 0.01);
    int reach = min(int(ceil(sigma * 2.5)), 30);
    float4 sum = sharp.SampleLevel(smooth_, at, 0);
    float total = 1.0;
    [loop] for (int k = 1; k <= reach; k++)
    {
        float w = exp(-0.5 * k * k / (sigma * sigma));
        float2 o = step_.xy * k;
        sum += (sharp.SampleLevel(smooth_, min(at + o, take.xy), 0) + sharp.SampleLevel(smooth_, at - o, 0)) * w;
        total += 2.0 * w;
    }
    return sum / total;
}

// Signed distance to a rounded rectangle about (0, 0) (negative inside), and the way out of it.
float3 rounded(float2 p, float2 half_, float r)
{
    float2 q = abs(p) - (half_ - r);
    float2 o = max(q, 0.0);
    float len = length(o);
    float d = len + min(max(q.x, q.y), 0.0) - r;
    float2 n = (q.x > 0.0 && q.y > 0.0) ? o / max(len, 1e-4) : (q.x > q.y ? float2(1, 0) : float2(0, 1));
    return float3(n * sign(p), d);
}

float3 saturate_colour(float3 c, float k)
{
    float l = dot(c, float3(0.2126, 0.7152, 0.0722));
    return saturate(l + (c - l) * k);
}

float4 lens(Screen i) : SV_Target
{
    float2 p = i.pos.xy;
    float2 half_ = glass.zw * 0.5;
    float2 mid = glass.xy + half_;
    float r = min(shape.x, min(half_.x, half_.y));
    float band = max(shape.y, 1.0);
    float s = shape.w;

    float3 g = rounded(p - mid, half_, r);
    float2 n = g.xy;
    float sd = g.z;
    float depth = max(-sd, 0.0);

    // A soft shadow round the glass (in the room the picture has for it).
    float under = 0.0;
    if (shade.x > 0.0)
    {
        float far = max(rounded(p - mid - float2(0, shade.z), half_, r).z, 0.0);
        under = shade.x * smoothstep(0.0, 1.0, 1.0 - far / shade.y);
    }
    float cover = saturate(0.5 - sd);
    if (cover <= 0.0)
        return float4(0, 0, 0, under);
    // Only the bent rim: further in, the live copy underneath shows, which is the same glass.
    float ring = clear.w > 0.5 ? 1.0 - smoothstep(0.6, 1.0, depth / max(shape.y, 1.0)) : 1.0;
    if (ring <= 0.0)
        return float4(0, 0, 0, 0);

    // The bevel: a quarter of a circle in section. How far the light is turned there follows from
    // how steep it is (Snell's law), most of all at the very edge.
    float x = 1.0 - saturate(depth / band);
    float steep = asin(min(x * x, 0.999));
    float inside = asin(sin(steep) / 1.5);
    float shift = shape.z * tan(steep - inside);

    float sharpness = lerp(clear.y, clear.x, x * x);
    float3 col = 0.0;
    // Each colour bends a little differently: a faint fringe where the bend is strong. (In the
    // middle, where nothing bends, once for all three.)
    float spread[3] = { 0.93, 1.0, 1.07 };
    [branch] if (shift < 0.25)
    {
        float2 from = p;
        if (clear.z > 0.5)
            from.x = 2.0 * mid.x - from.x;
        float2 at = clamp(origin.xy + from, 0.5, origin.zw);
        col = lerp(soft.SampleLevel(smooth_, at * texel.zw, 0).rgb, sharp.SampleLevel(smooth_, at * texel.xy, 0).rgb, sharpness);
    }
    else
    for (int k = 0; k < 3; k++)
    {
        float2 from = p + n * shift * spread[k];
        // (Flipped on screen: read what's behind where each spot will show.)
        if (clear.z > 0.5)
            from.x = 2.0 * mid.x - from.x;
        float2 at = clamp(origin.xy + from, 0.5, origin.zw);
        float frost = soft.SampleLevel(smooth_, at * texel.zw, 0)[k];
        float crisp = sharp.SampleLevel(smooth_, at * texel.xy, 0)[k];
        col[k] = lerp(frost, crisp, sharpness);
    }
    col = saturate_colour(col, tone.x);

    // The same shade as the live copy (`liquid::shade_table`). White words stay readable on dark
    // glass: what's bright behind is turned down, colours kept.
    col *= 1.0 - tone.y * smoothstep(0.55, 0.92, dot(col, float3(0.2126, 0.7152, 0.0722)));
    // Light glass lifts what's dark, for dark words, and is milky.
    if (tone.z > 0.0)
    {
        col += 0.18 * (1.0 - col) * (1.0 - col);
        col = lerp(col, float3(0.97, 0.97, 0.985), tone.z);
    }

    // Light gathered along the edge, from the top left and, fainter, from the far side, in the
    // colour of what's behind.
    float facing = dot(n, float2(-0.64, -0.77));
    float lit = facing > 0.0 ? facing * facing : 0.7 * facing * facing;
    float glow = exp(-depth / (4.0 * s)) * (0.25 + 0.75 * lit);
    float3 bright = saturate(saturate_colour(col, 1.15) * 1.2 + 0.3);
    col = lerp(col, bright, saturate(glow * tone.w));

    // (A pinch of noise, or smooth skies band.)
    col += (frac(52.9829189 * frac(dot(p, float2(0.06711056, 0.00583715)))) - 0.5) / 255.0;
    col = saturate(col);
    if (shade.w > 0.0)
    {
        // Only the rim, fading inwards: what the piece lies on shows through the middle. (Turned
        // down on dark glass, to sit with that shade.)
        float rim = saturate(1.0 - depth / band);
        float there = cover * shade.w * rim * rim;
        return float4(col * (tone.z > 0.0 ? 1.0 : 0.75) * there, there);
    }
    float there = cover * ring;
    return float4(col * there, there + under * (1.0 - cover));
}
