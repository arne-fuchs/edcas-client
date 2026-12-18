// The accretion disc among Elite's bodies (edcas.ini [CustomShaderEdcasDiscOver], README.md "Black holes",
// 2026-12-11). Elite draws its stars and the companion's body after the sky, each over whatever the sky holds: the
// disc, which the sky's shader draws (edcas_black_hole.hlsl), was behind all of them. That shader also writes, per
// pixel, the disc's light and how far along the ray the disc is (t100: rgb, a in light seconds, 0 where no disc
// is). This pass runs once a frame before the first draw of Elite's star surface shader (9649b8374f5c9aeb), over
// the whole picture with that draw's own state (depth test greater or equal, depth write, the viewport's depth 0
// to 1): it puts the disc's light back (over Elite's star sprites, drawn since) and writes the disc's depth, so
// that the bodies Elite draws from here on are tested against it: the companion is hidden where it lies behind
// the disc and covers it where it lies in front, and the ship and the cockpit, drawn before, stay in front.
//
// Elite's depth (ed_frame66805: the ship 2.668e-4 at 94 m, the companion 3.445e-12 at 7.26e9 m) is the clip
// position's z over w with the frame's view-projection in cb1[269] to cb1[272], bound to the pixel stage at that
// draw: clip = p.x cb1[269] + p.y cb1[270] + p.z cb1[271] + cb1[272], p relative to the camera in metres. The
// pixel's ray is where the clip x and y over w are the pixel's: the cross products below (at the picture's middle
// it is cb1[278], the view's forward axis).
cbuffer cb1 : register(b1)
{
	float4 cb1[335];
}

Texture2D<float4> t100 : register(t100);
Texture1D<float4> IniParams : register(t120);

void main(float4 pos : SV_Position, out float4 o0 : SV_Target0, out float depth : SV_Depth)
{
	float4 disc = t100.Load(int3(pos.xy, 0));
	// a: the distance in light seconds, negative for the hole's shadow behind the companion star. Run again after each
	// of Elite's star glow layers (z553 = 2, [CustomShaderEdcasHoleOver]) only the shadow before the star is drawn: those
	// layers add their light with no depth test, over the shadow the first run put down (ed_frame43580: a black patch
	// at the nearest depth came out lavender, 206 201 249, under the star's glow).
	bool late = IniParams.Load(int2(553, 0)).z > 1.5;
	if (late ? disc.a <= 0 : disc.a == 0)
		discard;
	uint w, h;
	t100.GetDimensions(w, h);
	float2 ndc = float2(2 * pos.x / w - 1, 1 - 2 * pos.y / h);
	float3 rx = float3(cb1[269].x, cb1[270].x, cb1[271].x);
	float3 ry = float3(cb1[269].y, cb1[270].y, cb1[271].y);
	float3 rz = float3(cb1[269].z, cb1[270].z, cb1[271].z);
	float3 rw = float3(cb1[269].w, cb1[270].w, cb1[271].w);
	float3 v = cross(ry, rw) * ndc.x + cross(rw, rx) * ndc.y + cross(rx, ry);
	v = normalize(dot(v, rw) < 0 ? -v : v);
	float3 p = v * (abs(disc.a) * 299792458.0);
	depth = (dot(p, rz) + cb1[272].z) / (dot(p, rw) + cb1[272].w);
	o0 = float4(disc.rgb, 1);
}
