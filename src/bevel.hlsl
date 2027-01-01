// The bent edge of one piece of liquid glass (see bevel.rs): every pixel of it worked out. The shape
// is a signed distance, and the edge of the glass in section a quarter of a circle.
Texture2D tex : register(t0);
SamplerState smooth_ : register(s0);
cbuffer Piece : register(b0)
{
    float4 piece;   // width, height, corner radius, how many of its px one drawn pixel is
    float4 at;      // where its corner is on the copy (px), and how large one of its px is there
    float4 bend;    // how far in the very edge looks, how wide the bent band is, how much rounder the corner bends
    float4 from;    // one px of the copy in texture coordinates; where the picture begins in what's drawn into
    float4 fade;    // glass that is only a rim: how strong at the edge, how wide (0: the edge of a whole piece); piece px per drawn pixel, across and down
};
float4 vs(uint id : SV_VertexID) : SV_Position
{
    float2 uv = float2((id << 1) & 2, id & 2);
    return float4(uv * float2(2, -2) + float2(-1, 1), 0, 1);
}
float inside(float2 p, float2 h, float r)
{
    float2 q = abs(p) - (h - r);
    return r - length(max(q, 0)) - min(max(q.x, q.y), 0);
}
float4 edge(float4 pos : SV_Position) : SV_Target
{
    float2 p = (pos.xy - from.zw) * fade.zw, h = piece.xy * 0.5, c = p - h;
    float least = min(h.x, h.y), r = min(piece.z, least), deep = inside(c, h, r);
    float cover = saturate(deep / piece.w + 0.5), reach = max(bend.y, fade.y);
    if (cover <= 0 || deep > reach) return 0;
    // The way out of the glass: at a corner, from the middle of one rounder than the shape's.
    float2 g = max(abs(c) - (h - min(r * bend.z, least)), 0), e = h - abs(c);
    float l = length(g);
    float2 n = (l > 1e-3 ? g / l : (e.x < e.y ? float2(1, 0) : float2(0, 1))) * (c < 0 ? -1.0 : 1.0);
    // (At the very edge one pixel spans a dozen of what's behind: looked at in several places.)
    float3 col = 0;
    int many = deep < bend.y * 0.2 ? 6 : 2;
    [loop] for (int j = 0; j < many; j++)
    {
        float d = max(deep + ((j + 0.5) / many - 0.5) * piece.w, 0), u = saturate(1 - d / bend.y);
        float2 seen = p - n * (bend.x * (1 - sqrt(max(1 - u * u, 0))) + d - deep);
        col += tex.SampleLevel(smooth_, (at.xy + seen * at.zw) * from.xy, 0).rgb;
    }
    // (Gone by the time the bend is, so it lies on the straight picture without a seam.)
    float rim = saturate(1 - deep / max(fade.y, 1e-3));
    cover *= fade.y > 0 ? fade.x * rim * rim : smoothstep(0.0, 0.22, 1 - deep / bend.y);
    return float4(col / many, 1) * cover;
}
