// EDCAS's temporal anti-aliasing (client 0.43.344, beta, off by default; README.md "Temporal anti-aliasing"): the sharpening after the filter.
// Taken over unchanged from the anti-aliasing trial's edcas_aa_trial_sharp.hlsl (ed-captures/aa-trial/addon23); the notes below
// name the trial step each part came with. Needs EDCAS's 3DMigoto build of 2026-12-07 or later (the camera's
// shift, rows 690 to 699); edcas.ini runs it only while the client's switch ($taa) is on.
// Trial (2026-12-02, HDR since trial 10): the filtered picture sharpened. The filter's mean over shifted frames
// is a little soft (each new frame is read between pixels); what goes on being kept is the soft picture, this
// only shows it: the middle pixel pushed away from the mean of its four neighbours, and held inside what the
// five of them span, so no edge gets a bright or dark rim it did not have. On values pressed into 0..1, as the
// filter's.
// 0.43.371 (2026-12-11): strength 0.25 (0.7 before). The filter now reads both pictures by a Lanczos curve and keeps
// them at 16 bits, so it is far less soft; at 0.7 a fine pattern overshot to 1.13 of the true picture (offline bench,
// ed-captures/aa-trial/night). The filter writes the kept picture into its own target now, and this pass is the only
// one that writes the scene's: the game gets the sharpened picture, the next frame keeps the unsharpened one.
Texture2D<float4> Kept : register(t110);

float3 press(float3 c) { c = max(c, 0); return c / (1 + max(c.r, max(c.g, c.b))); }
float3 unpress(float3 c) { return c / max(1 - max(c.r, max(c.g, c.b)), 1e-4); }

void main(float4 pos : SV_Position, out float4 o0 : SV_Target0)
{
	// the outer three pixels take the fourth's (edcas_aa_trial.hlsl: a shifted frame's undrawn edge)
	uint w, h;
	Kept.GetDimensions(w, h);
	int3 p = int3(clamp(pos.xy, 3.5, float2(w, h) - 3.5), 0);
	float3 c = press(Kept.Load(p).rgb);
	float3 n = press(Kept.Load(p + int3(0, -1, 0)).rgb), s = press(Kept.Load(p + int3(0, 1, 0)).rgb);
	float3 e = press(Kept.Load(p + int3(1, 0, 0)).rgb), v = press(Kept.Load(p + int3(-1, 0, 0)).rgb);
	float3 lo = min(c, min(min(n, s), min(e, v))), hi = max(c, max(max(n, s), max(e, v)));
	o0 = float4(unpress(clamp(c + 0.25 * (c - 0.25 * (n + s + e + v)), lo, hi)), 1);
}
