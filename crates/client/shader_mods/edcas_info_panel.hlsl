// The in-game info panel (README.md "In-game panel", client 0.43.304): lays a picture EDCAS paints over the
// finished frame (the back buffer, from [Present]), so over Elite's own 2D elements too and whatever shaders
// Elite drew with. The picture is a live texture (the DLL's live_file, 3DMigoto patch LiveTexture.cpp): raw
// RGBA8 as it goes to the display, with straight alpha. Drawn 1:1 at a picture height of 1080 and scaled with
// the height. The panel is the picture's top left part, row 620's z wide and w high in its pixels (the whole
// picture where they are 0). Its place: row 620's x and y, 0 to 1 across the room the panel has (0, 0 top left,
// 1, 1 bottom right), with a margin to the picture's edge.
Texture2D<float4> Panel : register(t110);
Texture1D<float4> IniParams : register(t120);

static const float MARGIN = 24;  // pixels at 1080

float4 main(float2 uv : TEXCOORD0, float4 position : SV_Position) : SV_Target
{
	float2 target = position.xy / max(uv, 1e-6);  // the picture's size in pixels
	float2 size;
	Panel.GetDimensions(size.x, size.y);
	float scale = target.y / 1080.0;
	float4 row = IniParams.Load(int2(620, 0));
	float2 anchor = saturate(row.xy);
	float2 box = float2(row.z > 0 ? min(row.z, size.x) : size.x, row.w > 0 ? min(row.w, size.y) : size.y);
	float2 origin = MARGIN * scale + anchor * (target - (box + 2 * MARGIN) * scale);
	float2 at = (position.xy - origin) / scale;  // in the panel's pixels, at their corners
	if (any(at < 0) || any(at >= box))
		discard;
	// Bilinear by hand (custom shaders have no sampler of their own here), clamped at the edge.
	float2 p = at - 0.5;
	float2 f = frac(p);
	int2 i = int2(floor(p));
	int2 hi = int2(size) - 1;
	float4 a = Panel.Load(int3(clamp(i, 0, hi), 0));
	float4 b = Panel.Load(int3(clamp(i + int2(1, 0), 0, hi), 0));
	float4 c = Panel.Load(int3(clamp(i + int2(0, 1), 0, hi), 0));
	float4 d = Panel.Load(int3(clamp(i + int2(1, 1), 0, hi), 0));
	// Premultiplied before the blend between texels, so a transparent texel's colour does not bleed in.
	a.rgb *= a.a; b.rgb *= b.a; c.rgb *= c.a; d.rgb *= d.a;
	float4 texel = lerp(lerp(a, b, f.x), lerp(c, d, f.x), f.y);
	if (texel.a <= 0)
		discard;
	return texel;
}
