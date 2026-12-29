// The cloud shader as the frame's one cloud pass (edcas.ini [CustomShaderEdcasCloudsFinal]), run
// after Elite's last full-size atmosphere draw into a half-size buffer, premultiplied; then
// edcas_clouds_composite.hlsl lays that buffer over the whole picture. The ground fog
// (edcas_fog.hlsl) goes into the same buffer, in front of the clouds or behind them, and the
// wind-blown dust (edcas_dust.hlsl) in front of both. The main gas's high clouds (highClouds, a thin
// shell) go with the clouds, the photochemical haze (photoHaze, closed form) behind clouds and fog.
// The second target (ResourceEdcasCloudDist, client 0.43.470) is for the temporal anti-aliasing, which looks a cloud's
// pixel back by the cloud's own distance: over the planet's rim the depth buffer holds the stars behind it, over the
// disc the ground under it, and both move otherwise than the cloud does (captures 264531 to 264533). x the clouds'
// distance along the view axis (log2 of metres, to 1 % in a half float), y how much of them is seen (0 to 1).
#define EDCAS_FINAL 1
#define CLOUDS_MAIN cloudsMain
#include "edcas_clouds.hlsl"
#include "edcas_fog.hlsl"
#include "edcas_dust.hlsl"
#include "edcas_lights.hlsl"
#include "edcas_aurora.hlsl"

#define DUST_SPLIT_FLOOR 1e-3
#define DUST_SPLIT_CLOUD 0.1
void main(float3 v0 : TEXCOORD0, float3 v1 : TEXCOORD1, float3 v2 : TEXCOORD2, float3 v3 : TEXCOORD3,
          out float4 o0 : SV_Target0, out float2 o1 : SV_Target1)
{
	// The frame's place inside the texel (cloudShift), and the ray less the scene's own shift: the depth under it is the
	// shifted frame's.
	float2 aside = cloudShift(), own = aside / 0.95 * 0.5;
	v1 += ddx(v1) * (aside.x - own.x) + ddy(v1) * (aside.y - own.y);
	v0.xy += ddx(v0.xy) * aside.x + ddy(v0.xy) * aside.y;
	// The pixel's view ray, once for every layer.
	Ray ray = rayOf(v0, v1);
	float4 clouds;
	cloudsMain(v0, v1, v2, v3, ray, clouds);
	// The main gas's high clouds over a trace gas's layer: behind it from below, in front from above.
	bool highInFront;
	float4 high = highClouds(v0, v1, ray, highInFront);
	float slabSeen = clouds.a * (highInFront ? 1 - high.a : 1), highSeen = high.a * (highInFront ? 1 : 1 - clouds.a);
	float seen = slabSeen + highSeen;
	float along = (slabSeen * slabAlong + highSeen * highAlong) / max(seen, 1e-6);
	o1 = along > 0 ? float2(log2(along / length(cb1[19].xyz) * dot(normalize(v1), cb1[278].xyz)), seen) : 0;
	clouds = highInFront ? high + (1 - high.a) * clouds : clouds + (1 - clouds.a) * high;
	bool inFront;
	float4 fog = groundFog(v0, v1, ray, inFront);
	o0 = inFront ? fog + (1 - fog.a) * clouds : clouds + (1 - clouds.a) * fog;
	// The photochemical haze behind both (closed form, photoHaze).
	float4 haze = photoHaze(v0, v1, ray);
	o0 += (1 - o0.a) * haze;
	// The dust haze (closed form, dustHaze). Until client 0.43.510 all of it lay behind the clouds; but the
	// dust is in the lowest kilometres and a cloud seen from the ground is over it, so the clouds stood clean
	// and white before a sky full of dust (four raters of four, 2026-12-25). The share of the column under a
	// layer (dustBefore) now lies in front of that layer, the rest behind; where no cloud is, nothing changes.
	float4 dusty = dustHaze(ray);
	float before = 0;
	if (seen > 1e-4 && dusty.a > 0)
		before = (slabSeen * max(dustBefore(loadSlab().shellN), dustBeforeAlong(ray, slabAlong)) + highSeen * max(dustBefore(highShell()), dustBeforeAlong(ray, highAlong))) / seen;
	// What the dust lets through, no less than DUST_SPLIT_FLOOR: along the horizon in a storm it is under a
	// millionth, where 1 - alpha has a few steps left. Under the floor no cloud shows through anyway.
	float through = max(1 - dusty.a, DUST_SPLIT_FLOOR);
	float frontA = 1 - pow(through, before);
	float backA = 1 - through / (1 - frontA);
	float4 dustColour = dusty / max(dusty.a, 1e-6);
	float4 split = o0 + (1 - o0.a) * dustColour * saturate(backA);
	split = dustColour * frontA + (1 - frontA) * split;
	// Faded in over the first tenth of cloud: the dust in front also lies before the photochemical haze,
	// and with a trace of cloud deciding that, the sky's colour stepped at the edge of every faint sheet
	// (`ed_frame175545` with x531 at 1.5, 2026-12-25).
	o0 = lerp(o0 + (1 - o0.a) * dusty, split, saturate(seen / DUST_SPLIT_CLOUD));
	// The aurora (edcas_aurora.hlsl): light without alpha, behind the clouds from below, before them from above its foot.
	float3 auroraBehind, auroraOnLand;
	float auroraInFront;
	auroraNight(ray, normalize(cb1[3].xyz), auroraBehind, auroraInFront, auroraOnLand);
	o0.rgb += lerp(1 - o0.a, 1, auroraInFront) * auroraBehind;
	float4 dust = groundDust(v0, v1, ray);
	o0 = dust + (1 - dust.a) * o0;
	// Elite's lamps in the cloud and fog, near the camera: in front of both.
	o0.rgb += lightsInMedium(v0, v1, ray);
}
