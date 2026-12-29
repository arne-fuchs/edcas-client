// How the camera moves over the planet, for the sand grains that fly past a ship (edcas_dust.hlsl grainsAt, client
// 0.43.561). Run once a frame from edcas.ini's [Present] after a frame that drew ground, so both eyes in VR read the same.
//
// Was and the target are 3 x 1 texels, the same memory a frame apart:
//   0: xyz the camera's place less texel 1's anchor, metres (Elite's cb2[14], edcas_dust.hlsl camPlace); w 1 once written
//   1: xyz the anchor (cb2[13]); w `time` when that frame was drawn
//   2: xyz the camera's velocity in the planet's frame, m/s, smoothed over WAY_SECONDS; w 1 once written
// Smoothed, because the clock is read when our passes run and the ship was moved for a moment some milliseconds off it: at
// 100 frames a second that is a tenth of the speed up and down, and the streaks' direction would shake with it.
cbuffer GroundCb : register(b12)
{
	float4 groundCb[16];
}
Texture2D<float4> Was : register(t111);
Texture1D<float4> IniParams : register(t120);

#define WAY_SECONDS 0.25
// A frame this long says nothing of the speed now (a pause, looking away from all ground), and neither does a place this
// far off for its time (a respawn, another planet): the way starts anew.
#define WAY_LONGEST 0.5
#define WAY_FASTEST 1000.0

float4 main(float4 pos : SV_Position) : SV_Target0
{
	int texel = (int)pos.x;
	float now = IniParams.Load(int2(515, 0)).z;
	float3 anchor = -groundCb[13].xyz, fine = -groundCb[14].xyz;
	if (texel == 0)
		return float4(fine, 1);
	if (texel == 1)
		return float4(anchor, now);
	float4 place = Was.Load(int3(0, 0, 0)), before = Was.Load(int3(1, 0, 0)), way = Was.Load(int3(2, 0, 0));
	float dt = now - before.w;
	// The clock did not move or went back: keep what there is.
	if (place.w > 0 && dt <= 0.0005 && dt > -1)
		return way;
	// The anchors apart: they are kilometres, their difference is exact.
	float3 step = ((anchor - before.xyz) + (fine - place.xyz)) / max(dt, 0.0005);
	if (!(place.w > 0 && dt > 0 && dt < WAY_LONGEST && dot(step, step) < WAY_FASTEST * WAY_FASTEST))
		return 0;
	return float4(way.w > 0 ? lerp(way.xyz, step, 1 - exp(-dt / WAY_SECONDS)) : step, 1);
}
