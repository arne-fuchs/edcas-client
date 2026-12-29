// EDCAS's temporal anti-aliasing (client 0.43.344, beta, off by default; README.md "Temporal anti-aliasing"): the filter.
// Taken over from the anti-aliasing trial's edcas_aa_trial.hlsl (ed-captures/aa-trial/addon23, addon24 since 0.43.345); the notes below
// name the trial step each part came with. Needs EDCAS's 3DMigoto build of 2026-12-07 or later (the camera's
// shift, rows 690 to 699); edcas.ini runs it only while the client's switch ($taa) is on.
// 0.43.349: in the near zone the filter takes the marking pass's block decision (Move.y 66: rides with the camera,
// compare unmoved; 64: moved) instead of its per-pixel guess, when the camera turned more than half a pixel (trial 36).
// 0.43.361 handed near blocks their own way, found in the picture; 0.43.363 took that out again: while the camera turns,
// the near zone now keeps nothing that does not fit (see "0.43.363" at the end).
// 0.43.365: while the camera turns, the cockpit is read back along its own way, from the ship's record (edcas_taa_way.hlsl);
// 0.43.363's near zone stays as the fallback where that way does not hold.
// 0.43.351: while the camera moves, the weak marks no longer switch off the widening of the hold by the frame
// before; in every camera turn they had, and thin lines crawled with this frame's shift (trial 38, addon38).
// 0.43.352: at rest, the test whether the 3 x 3 changed counts what the kept range held over the last eight frames
// as unchanged; a dot or an edge thinner than a pixel no longer drops the kept value at every shift (trial 43).
// 0.43.353: the kept picture's share stays at 0.95 while the camera moves (it fell to 0.85 with the move), trial 44a.
// 0.43.371 (2026-12-11): both pictures read by a Lanczos curve, the kept picture at 16 bits in its own target (o0 is
// ResourceEdcasTaaKept now, the sharpening writes the scene), the share 0.85 off the pixel grid, and blocks with their
// own way from the marking pass (a station turning by itself). Measured: ed-captures/aa-trial/night, design "cand8".
// Trial (2026-12-02): a temporal filter over the finished frame. The scene is drawn from a camera shifted by
// a part of a pixel, another one each frame (the trial dll, x690); this keeps a running mean of the frames,
// so an edge's pixels end up with the share of the edge that covers them. The kept picture is read where the
// pixel's place was in the frame before (z690 on: the camera's turn between the two frames, IniParams rows
// 692 to 694 from the trial dll; right for what is far off or moves with the world) and held to what the
// 3 x 3 pixels round the place show now, so that what the look back gets wrong leaves no trail.
Texture2D<float4> Now : register(t110);
Texture2D<float4> History : register(t111);
// The scene's depth, put there by the trial dll (reversed: the near plane's z over the distance along the view).
Texture2D<float4> Depth : register(t112);
// Trial 12: the frame before as it was drawn (shifted otherwise than this one), for the hold's range.
Texture2D<float4> Prev : register(t113);
// Trial 13: the hold's range as the frames before left it (pressed values), low and high end.
Texture2D<float4> RunLo : register(t114);
Texture2D<float4> RunHi : register(t115);
// Trial 13: the scene's depth of the frame before.
Texture2D<float4> DepthWas : register(t116);
// Trial 17: how each block of 8 x 8 pixels moved on its own (edcas_aa_trial_move.hlsl), in its middle pixel.
Texture2D<float4> Move : register(t117);
// 0.43.365: the cockpit's way back (edcas_taa_way.hlsl): texels 0 to 3 a 4 x 4 like rows 695 to 698, texel 4 x 1 when
// it holds this frame.
Texture2D<float4> ShipWay : register(t119);
Texture1D<float4> IniParams : register(t120);
// 0.43.406: the scene just before and just after Elite's speed dust drew (edcas.ini [ShaderOverrideEdcasTaaDust]); null
// in a frame without it.
Texture2D<float4> DustPre : register(t121);
Texture2D<float4> DustPost : register(t122);
// 0.43.407: 1 on the own ship's hull outside the cockpit (edcas_taa_hull.hlsl); null in a frame without it.
Texture2D<float4> Hull : register(t123);
// 0.43.409: the far world's own way past the camera, from the planet's place (edcas_taa_planet.hlsl); 1 x 1.
Texture2D<float4> Planet : register(t124);
// 0.43.446: a black hole's picture's own way since the frame before, pixels (edcas_black_hole.hlsl o2; 0 elsewhere)
Texture2D<float4> HoleWay : register(t125);
// 0.43.470: how far the clouds of edcas_clouds_final.hlsl are; null in a frame without them.
Texture2D<float2> CloudDist : register(t126);
// 0.43.533: the terrain mask (ground_tint.py mask: the ground's distance from the camera along the ray, metres, 0 no
// ground; null in a frame without a ground draw). Ground is never the ship round the camera (see groundThere).
Texture2D<float> Ground : register(t127);
#include "edcas_taa_cloud.hlsl"

// Trial 10: the filter works on the scene's HDR picture, before the HUD. A mean of raw HDR values lets one very
// bright sample outweigh all others (an edge against a lamp would stay stepped), so the mean and the hold are
// taken on values pressed into 0..1 and the result is pressed back.
float3 press(float3 c) { c = max(c, 0); return c / (1 + max(c.r, max(c.g, c.b))); }
float3 unpress(float3 c) { return c / max(1 - max(c.r, max(c.g, c.b)), 1e-4); }

// 0.43.371 (2026-12-11): both pictures are read between pixels by a Lanczos curve of radius 3 (the 6 x 6 pixels
// round the place), the weights normalised to sum 1. Measured over the offline bench (ed-captures/aa-trial/night):
// the new frame read straight between its 2 x 2 nearest pixels kept fine detail at 0.56 of the true picture at rest,
// and the kept picture read by a Catmull-Rom curve every frame at a place off the grid drifted further from the
// truth than the filter off in a slow move (0.1 to 0.3 px a frame). The weights are computed per axis (6 + 6) and
// multiplied: the same as the 36 products of the two-dimensional kernel.
float lanczos(float x)
{
	x = abs(x);
	if (x < 1e-4)
		return 1;
	if (x >= 3)
		return 0;
	float a = 3.14159265 * x;
	return 3 * sin(a) * sin(a / 3) / (a * a);
}

void lanczosWeights(float2 t, out float wx[6], out float wy[6])
{
	for (int k = 0; k < 6; k++) {
		wx[k] = lanczos(k - 2 - t.x);
		wy[k] = lanczos(k - 2 - t.y);
	}
}

// The kept picture. 0.43.371: kept in an own R16G16B16A16_FLOAT target (edcas.ini [ResourceEdcasTaaKept]); in the
// scene's R11G11B10 (6 bits of mantissa) an update of 5 % often did not change the stored value at all, and the
// kept picture stalled (pixels over 4 of 255 off the truth at rest: 11 % before, 5 % in the own target). Its alpha
// is now a real channel: an empty (first frame's) target reads 0 and keeps nothing; else how many frames it is worth (countOf).
float4 keptLoad(int2 i, int2 size)
{
	float4 k = History.Load(int3(clamp(i, 0, size - 1), 0));
	return float4(press(k.rgb), k.a);
}

// The kept picture at a place between pixels. 0.43.371: Lanczos (above) instead of the Catmull-Rom curve through
// the 4 x 4 (since 2026-12-03); a place on the pixel grid (a camera at rest, a block riding with it) is loaded as it
// is, so the kept picture is not resampled at all there.
float4 keptAt(float2 px, int2 size)
{
	float2 f = px - 0.5;
	int2 i = int2(floor(f));
	float2 t = f - i;
	if (all(abs(t) < 0.004))
		return keptLoad(i, size);
	float wx[6], wy[6];
	lanczosWeights(t, wx, wy);
	float4 sum = 0;
	float ws = 0;
	for (int y = 0; y < 6; y++)
		for (int x = 0; x < 6; x++) {
			float k = wx[x] * wy[y];
			sum += k * keptLoad(i + int2(x - 2, y - 2), size);
			ws += k;
		}
	sum /= ws;
	return float4(saturate(sum.rgb), sum.a);
}

// The new frame at a place between pixels. 0.43.371: Lanczos instead of the straight mix of the 2 x 2 nearest
// (fine detail 0.56 of the true picture at rest with that); the caller clamps it to its own 3 x 3's range, so the
// curve's ringing never leaves what the pixels round it hold.
float3 nowLoad(int2 i, int2 size)
{
	return press(Now.Load(int3(clamp(i, 0, size - 1), 0)).rgb);
}

float3 nowAt(float2 px, int2 size)
{
	float2 f = px - 0.5;
	int2 i = int2(floor(f));
	float2 t = f - i;
	float wx[6], wy[6];
	lanczosWeights(t, wx, wy);
	float3 sum = 0;
	float ws = 0;
	for (int y = 0; y < 6; y++)
		for (int x = 0; x < 6; x++) {
			float k = wx[x] * wy[y];
			sum += k * nowLoad(i + int2(x - 2, y - 2), size);
			ws += k;
		}
	return sum / ws;
}

// A block's entry in Move. Move is an eighth of the scene each way since 0.43.361, a pixel per block of 8 x 8
// (before: the scene's size, the entry in the block's middle).
float4 moveAt(int2 b)
{
	uint mw, mh;
	Move.GetDimensions(mw, mh);
	return Move.Load(int3(clamp(b, 0, int2(mw, mh) - 1), 0));
}

// 0.43.363: the camera's turn at a pixel (pixels a frame) from which the near zone counts as turning, and by which it
// does fully: the cockpit moves about half that, so a kept picture riding with the camera is a twentieth of a pixel
// to a fifth off at TURN0 to TURN1.
static const float TURN0 = 0.1;
static const float TURN1 = 0.4;
// 0.43.365: the cockpit's lighting while it turns (see the end): a change over SHADE takes at most SHADE_SHARE kept.
static const float SHADE = 0.02;
static const float SHADE_SHARE = 0.3;
// 0.43.426: the cap's threshold rises by SHADE_EDGE of this frame's 3 x 3 range, so an edge's stair steps keep the kept picture.
static const float SHADE_EDGE = 0.5;

// 0.43.429: how many frames a kept value is worth, in its alpha: 0.6 + 0.02 a frame, 1 at 20 (a full one); 0.25 marks the
// speed dust, 0 nothing kept.
static const float FULL = 20;
float countOf(float a)
{
	return a < 0.5 ? 0 : clamp((a - 0.6) * 50, 1, FULL);
}

float4 shipWay(int i)
{
	uint kw, kh;
	ShipWay.GetDimensions(kw, kh);
	return kw >= 5 ? ShipWay.Load(int3(i, 0, 0)) : 0;
}

bool moveFits(uint w, uint h)
{
	uint mw, mh;
	Move.GetDimensions(mw, mh);
	return mw * 8 + 8 > w && mw * 8 < w + 8 && mh * 8 + 8 > h && mh * 8 < h + 8;
}

// 0.43.533: the pixel shows the planet's ground. What is nearer than w690 metres counted as the ship round the camera
// (30 m where there is a cockpit), and flying low the ground is: while the camera turned, the ground 2 to 27 m off was
// read back along the ship's way, 8 px a frame off over half the picture (the owner: "ground fog smears when moving",
// captures 175887 to 175889: the ground moved -9.9 2.0, read at -2.3 0.9). The mask holds the distance along the ray and
// `metres` is the depth along the view's axis, at most the ray and no less than about half of it at the picture's corner:
// the cockpit in front of ground is nearer than that, but for ground under 2 or 3 m, where the ship hardly moves over it.
bool groundThere(int2 px, float metres, uint w, uint h)
{
	uint gw, gh;
	Ground.GetDimensions(gw, gh);
	if (gw != w || gh != h)
		return false;
	float ray = Ground.Load(int3(clamp(px, 0, int2(w, h) - 1), 0));
	return ray > 0 && metres < 1.02 * ray + 0.2 && metres > 0.5 * ray;
}

void main(float4 at : SV_Position, out float4 o0 : SV_Target0, out float4 o1 : SV_Target1, out float4 o2 : SV_Target2)
{
	uint w, h;
	Now.GetDimensions(w, h);
	float2 size = float2(w, h);
	// Trial 11: the picture's outer three pixels take the fourth's result. A shifted frame leaves its last
	// row or column of pixels undrawn (black in the scene's picture, both of the owner's captures of
	// 2026-12-04: the bottom row at a shift upwards, the right column at one to the left), and the mean of
	// that was a dark line that flickered (the owner: the lowest line of pixels in the pause menu).
	float4 pos = float4(clamp(at.xy, 3.5, size - 3.5), at.zw);
	int3 p = int3(pos.xy, 0);
	// The new frame is read where it would lie without this frame's shift (row 691 from the trial dll: the
	// shift in the scene's pixels and the scene's size): a line one pixel thin then stays in its pixel from
	// frame to frame, and the kept picture of it is not thrown out by the hold below. The shift is under a
	// pixel, so the place read lies inside the 3 x 3 the hold is taken from.
	float4 moved = IniParams.Load(int2(691, 0));
	float2 shift = moved.z > 0 ? moved.xy * size / moved.zw : 0;
	float3 lo = 1, hi = 0;
	float3 near9[9];
	for (int y = -1; y <= 1; y++) {
		for (int x = -1; x <= 1; x++) {
			float3 c = press(Now.Load(p + int3(x, y, 0)).rgb);
			near9[(y + 1) * 3 + x + 1] = c;
			lo = min(lo, c);
			hi = max(hi, c);
		}
	}
	// 0.43.371: read by the Lanczos curve and clamped to this pixel's 3 x 3 range (taken first, above)
	float3 now = clamp(nowAt(pos.xy + shift, int2(w, h)), lo, hi);
	o1 = float4(lo, 1);
	o2 = float4(hi, 1);
	float4 sw = IniParams.Load(int2(690, 0));
	float4 r0 = IniParams.Load(int2(692, 0)), r1 = IniParams.Load(int2(693, 0)), r2 = IniParams.Load(int2(694, 0));
	float2 before = pos.xy;
	bool cloudy = false;	// 0.43.470: the pixel went by a cloud's distance
	float2 holeOff = 0;	// 0.43.446: a black hole's picture's own way at this pixel (HoleWay)
	bool inside = true;
	float2 uv = pos.xy / size;
	// y690 6 (test): clip space's y taken as running down the screen.
	float ys = sw.y > 5.5 && sw.y < 6.5 ? -1 : 1;
	float3 ndc = float3(uv.x * 2 - 1, ys * (1 - uv.y * 2), 1);
	// z690 2: with the pixel's depth, the camera's way as well as its turn (rows 695 to 698). What is nearer
	// than w690 metres counts as the ship round the camera, which stays where it is in the picture.
	uint dw, dh;
	Depth.GetDimensions(dw, dh);
	float z = dw > 0 ? Depth.Load(int3(uv * float2(dw, dh), 0)).r : 0;
	float metres = z > 0 ? IniParams.Load(int2(699, 0)).x / z : 1e9;
	// 0.43.407: the ship round the camera is what is nearer than w690 metres, and the own hull farther off (the user:
	// "when turning the ship, the ship itself outside the cockpit smeares", capture 94983: the nose 30 to 150 m away,
	// read back as the world, 5 pixels a frame off; its blocks taken as riding with the camera, 0.7 off). The hull counts
	// only while the ship's way holds; without it the hull is left to the world's rules, as before.
	uint uw, uh;
	Hull.GetDimensions(uw, uh);
	bool hull = sw.w > 0 && uw == w && uh == h && Hull.Load(p).r > 0.5 && shipWay(4).x > 0.5;
	bool ours = (metres < sw.w && !groundThere(p.xy, metres, w, h)) || hull;
	if (sw.y > 1.5 && sw.y < 3.5) {
		// y690 2: the distance as a picture, white at 100 m, for checking that the depth arrives.
		o0 = float4(saturate(metres / 100).xxx * 4, 1);
		return;
	}
	// Where the pixel was if it belongs to the world: by the camera's turn (and way, with the depth).
	bool looked = false;
	if (sw.z > 1.5 && IniParams.Load(int2(694, 0)).w > 0.5 && dw > 0) {
		float4 c = float4(ndc.xy, z, 1);
		float4 was = float4(dot(IniParams.Load(int2(695, 0)), c), dot(IniParams.Load(int2(696, 0)), c),
		                    dot(IniParams.Load(int2(697, 0)), c), dot(IniParams.Load(int2(698, 0)), c));
		// 0.43.409: beyond 100 km the world moved past the camera besides (supercruise: the user, "the planets smears
		// when passing by"). Nearer the camera's rows hold it all, and the planet's way could be counted twice.
		if (metres > 1e5 && z > 0) {
			float4 pw = Planet.Load(int3(0, 0, 0));
			if (pw.w > 0.5)
				was.xyw += pw.xyz * z;
		}
		float2 uvWas = float2(was.x / was.w * 0.5 + 0.5, 0.5 - ys * was.y / was.w * 0.5);
		// 0.43.470: a cloud's pixel goes by the cloud's own distance. Over the planet's rim the depth holds nothing (the
		// stars' way: the rim's clouds were read 1.3 px off and torn, captures 264531 to 264533), over the disc the ground.
		// As a way beside the depth's own (holeOff): a star seen through a thin cloud keeps its place, below.
		float zCloud = ours ? z : cloudDepth(uv, z, IniParams.Load(int2(699, 0)).x);
		if (zCloud != z) {
			float4 cc = float4(ndc.xy, zCloud, 1);
			float4 wc = float4(dot(IniParams.Load(int2(695, 0)), cc), dot(IniParams.Load(int2(696, 0)), cc),
			                   dot(IniParams.Load(int2(697, 0)), cc), dot(IniParams.Load(int2(698, 0)), cc));
			if (IniParams.Load(int2(699, 0)).x > 1e5 * zCloud) {
				float4 pc = Planet.Load(int3(0, 0, 0));
				if (pc.w > 0.5)
					wc.xyw += pc.xyz * zCloud;
			}
			float2 uvCloud = float2(wc.x / wc.w * 0.5 + 0.5, 0.5 - ys * wc.y / wc.w * 0.5);
			if (wc.w > 0) {
				holeOff = (uvCloud - uvWas) * size;
				cloudy = true;
				uvWas = uvCloud;
			}
		}
		// 0.43.446: a black hole's shadow and glow slide past the stars in supercruise (the hole 1.75 ls off, 4 px a frame
		// off the turn's place: its rim in 8 px blocks, captures 18784 to 18786); the sky's shader says by how much.
		uint qw, qh;
		HoleWay.GetDimensions(qw, qh);
		if (qw == w && qh == h && (z == 0 || metres > 1e5)) {	// the sky and the hole's shadow, never the ship
			float2 hole = HoleWay.Load(int3(pos.xy, 0)).xy;
			holeOff += hole;
			uvWas += hole / size;
		}
		inside = was.w > 0 && all(uvWas >= 0) && all(uvWas <= 1);
		before = uvWas * size;
		looked = true;
	} else if (sw.z > 0.5 && r0.w > 0.5) {
		float3 was = float3(dot(r0.xyz, ndc), dot(r1.xyz, ndc), dot(r2.xyz, ndc));
		float2 uvWas = float2(was.x / was.z * 0.5 + 0.5, 0.5 - ys * was.y / was.z * 0.5);
		inside = was.z > 0 && all(uvWas >= 0) && all(uvWas <= 1);
		before = uvWas * size;
		looked = true;
	}
	// 2026-12-07 (client 0.43.345): the marking pass found that this block fits the frame before unmoved better than
	// moved by the camera's turn (y 65): the scene rides with the camera, as a rotating station's inside does seen
	// from its pad (the owner at Legions Point: the whole picture shook). The kept picture is read unmoved there.
	if (looked && !ours) {
		if (moveFits(w, h)) {
			float4 mb = moveAt(p.xy >> 3);
			if (mb.y > 64.5) {
				// 0.43.371: x 64, the block rides with the camera; any other x is the block's own way (x and w, in
				// pixels a frame) that the marking pass found against the frame eight back: a station turning by
				// itself while the camera's rows say it stands (captures 57586, 26808, 74172: half a pixel a frame).
				before = pos.xy + (mb.x != 64 ? float2(mb.x, mb.w) : 0);
				holeOff = 0;
				inside = all(before >= 0) && all(before <= size);
			}
		}
	}
	// 0.43.363: the camera's turn at this pixel in pixels a frame (rows 692 to 694), from TURN0 to TURN1 smoothly; 0 at rest.
	float turned = 0;
	if (r0.w > 0.5) {
		float3 t3 = float3(dot(r0.xyz, ndc), dot(r1.xyz, ndc), dot(r2.xyz, ndc));
		turned = t3.z > 0 ? length(float2(t3.x / t3.z * 0.5 + 0.5, 0.5 - ys * t3.y / t3.z * 0.5) * size - pos.xy) : 1e3;
	}
	float moving = smoothstep(TURN0, TURN1, turned);
	// 0.43.365: while the camera turns, the ship round it is read back along the ship's own way: the game places the
	// cockpit by its instance record, and edcas_taa_way.hlsl turned this frame's and the last frame's records into a 4 x 4
	// (to 0.03 px against the cockpit's vertices, captures 45207 to 45209). At rest nothing changes (moving 0). Where the
	// way does not hold (no record, on foot, another view: see edcas_taa_way.hlsl) 0.43.363's near zone below takes over.
	bool ship = false;
	// 0.43.430: a pixel on the edge of the cockpit or the hull shows the ship under one shift and the sky behind it under the next.
	// By its own depth alone it looked back along the sky's way whenever it showed the sky, lost what it had kept of the edge, and the
	// window's frame stood in stair steps in a turn (the user: "only while turning"). So beside the ship it goes the ship's way.
	float zShip = z;
	if (looked && !ours && moving > 0 && shipWay(4).x > 0.5) {
		int2 ze = int2(uv * float2(dw, dh));
		for (int ye = -1; ye <= 1; ye++) {
			for (int xe = -1; xe <= 1; xe++) {
				float zn = Depth.Load(int3(clamp(ze + int2(xe, ye), 0, int2(dw, dh) - 1), 0)).r;
				bool shipThere = zn > 0 && IniParams.Load(int2(699, 0)).x < sw.w * zn
				                 && !groundThere(p.xy + int2(xe, ye), IniParams.Load(int2(699, 0)).x / zn, w, h);
				if (!shipThere && uw == w && uh == h && sw.w > 0)
					shipThere = Hull.Load(int3(clamp(p.xy + int2(xe, ye), 0, int2(w, h) - 1), 0)).r > 0.5;
				if (shipThere && zn > zShip) {
					zShip = zn;
					ours = true;
				}
			}
		}
	}
	if (looked && ours && (moving > 0 || hull) && shipWay(4).x > 0.5) {
		float4 c = float4(ndc.xy, zShip, 1);
		float4 was = float4(dot(shipWay(0), c), dot(shipWay(1), c), dot(shipWay(2), c), dot(shipWay(3), c));
		float2 uvWas = float2(was.x / was.w * 0.5 + 0.5, 0.5 - ys * was.y / was.w * 0.5);
		inside = was.w > 0 && all(uvWas >= 0) && all(uvWas <= 1);
		before = uvWas * size;
		ship = true;
	}
	if (sw.y > 7.5 && sw.y < 8.5) {
		// y690 8: red where the ship's way is used, green the camera's turn weight.
		o0 = float4(ship ? 1 : 0, moving, 0, 1);
		return;
	}
	if (sw.y > 3.5 && sw.y < 4.5) {
		// y690 4: how far the look back reaches, red and green a pixel each way at 1/8, blue where it leaves the picture.
		o0 = float4(abs(before - pos.xy) / 8, inside ? 0 : 1, 1);
		return;
	}
	// Trial 17: what moved on its own (a door's leaf sliding in its plane). The pixel's block and the four next
	// to it each name a way (a leaf's edge runs through blocks); the pixel takes the one at which its own
	// 3 x 3 fits the frame before clearly better than without, and is looked back to from there.
	float2 own = 0;
	// trial 21: a block that does not fit the frame before, or one next to it: the hold is not widened there
	bool rough = false;
	if (inside && moveFits(w, h) && !(looked && ours)) {
		int2 bc = p.xy >> 3;
		bool some = false;
		bool weak = moveAt(bc).z > 0.25;
		for (int my = -2; my <= 2; my++) {
			for (int mx = -2; mx <= 2; mx++) {
				float mz = moveAt(bc + int2(mx, my)).z;
				bool nextTo = max(abs(mx), abs(my)) < 2;
				some = some || (mz > 0.75 && (weak || nextTo));
				rough = rough || (mz > 0.25 && nextTo);
			}
		}
		// trial 19: no looking back along the way (block ways tore the leaf); what moves shows the frame as it is
		if (some) {
			own = 8;
			inside = false;
		}
	}
	if (sw.y > 6.5 && sw.y < 7.5) {
		// y690 7: the way found, red to the right and green down (a pixel 1/16), blue the other way.
		o0 = float4(max(own.x, 0) / 16, max(own.y, 0) / 16, max(-own.x, -own.y) / 16, 1);
		return;
	}
	float4 kept = keptAt(before, int2(w, h));
	// 0.43.446: Elite's star sprites over a black hole's glow move with the sky, not with the hole: where the kept
	// colour at the turn's place alone fits this pixel's surroundings better, that one is taken (the near zone's rule
	// below; without it each star stood twice, 3.6 px apart, captures 18784 to 18786).
	if (any(holeOff != 0) && inside && kept.a > 0.5) {
		float2 alt = before - holeOff;
		float4 sky = keptAt(alt, int2(w, h));
		float3 offA = kept.rgb - clamp(kept.rgb, lo, hi), offB = sky.rgb - clamp(sky.rgb, lo, hi);
		float errA = dot(abs(offA), 1) + 0.25 * dot(abs(kept.rgb - now), 1);
		float errB = (sky.a > 0.5 && all(alt >= 0) && all(alt <= size) ? dot(abs(offB), 1) + 0.25 * dot(abs(sky.rgb - now), 1) : 1e9);
		// 0.43.470: in the sky's clouds a star is told by its shape: a point, brighter than anything two pixels off, where a
		// wisp goes on into that ring. Its pixels take the stars' place. And no pixel there keeps more light than stands
		// round it now: a star's light, taken along the cloud's way, left a tail of some pixels.
		if (cloudy && z == 0) {
			float ring = 0;
			for (int yr = -2; yr <= 2; yr++)
				for (int xr = -2; xr <= 2; xr++)
					if (max(abs(xr), abs(yr)) == 2)
						ring = max(ring, dot(press(Now.Load(p + int3(xr, yr, 0)).rgb), 1));
			kept.rgb = min(kept.rgb, hi);
			if (dot(hi, 1) > 1.1 * ring && sky.a > 0.5) {
				errA = 1e9;
				errB = 0;
			}
		}
		if (errA > 0.05 && errB < 0.5 * errA) {	// a clear misfit only (a star's sprite): at an even choice the dark pixels on the hole's rim flipped
			kept = sky;
			before = alt;
		}
	}
	// The ship round the camera (nearer than w690 metres) is in one of two states, and nothing here says
	// which: the pilot's head turns in a ship that holds still to the world (the cockpit crosses the screen as
	// the world does), or the ship turns and the head holds still in it (the cockpit stays in its pixels). So
	// both places are read, and the one whose kept colour fits what the pixel's surroundings show now is
	// taken. (Trial 10 took the second state always: deco and panels smeared when the owner looked around,
	// 2026-12-03.) When both turn at once neither fits, and the hold to the surroundings is all there is.
	// Trial 36: the marking pass decided for the block whether the near zone rides with the camera (y 66) or moved
	// by its turn (y 64), from the kept picture; the per-pixel guess below only where it could not (no kept picture
	// yet, or no camera move: y 64 with nothing to choose).
	int near36 = 0;
	if (looked && ours && !ship) {
		if (moveFits(w, h) && any(abs(before - pos.xy) > 0.5)) {
			near36 = moveAt(p.xy >> 3).y > 65.5 ? 2 : 1;
		}
	}
	if (near36 == 2) {
		kept = keptAt(pos.xy, int2(w, h));
		before = pos.xy;
		inside = true;
	} else if (near36 == 0 && looked && ours && !ship) {
		float4 stay = keptAt(pos.xy, int2(w, h));
		float3 offA = kept.rgb - clamp(kept.rgb, lo, hi), offB = stay.rgb - clamp(stay.rgb, lo, hi);
		float errA = (inside && kept.a > 0.5 ? dot(abs(offA), 1) + 0.25 * dot(abs(kept.rgb - now), 1) : 1e9);
		float errB = (stay.a > 0.5 ? dot(abs(offB), 1) + 0.25 * dot(abs(stay.rgb - now), 1) : 1e9);
		if (errB <= errA) {
			kept = stay;
			before = pos.xy;
			inside = true;
		}
	}
	// The kept picture's alpha is 1 once one was written; before that there is none.
	// A twentieth of each new frame: at a tenth a still picture's edges still trembled, each frame's own
	// stair steps showing through by that tenth (the free camera in the test game, 2026-12-02: 1.7 % of the
	// pixels over 10 of 255 from frame to frame, 0.15 % without the filter).
	// Trial 13: a pixel whose depth is not within the depths the frame before had round the place looked back
	// to shows something else now: a door slid away from in front of it, or into it. Elite hands out no
	// picture of how things move, so the kept picture of such a pixel is of the wrong thing; where its colour
	// lay inside the hold's range (a grey door before a grey wall) it stayed and faded slowly: the owner's
	// carrier and lift doors smeared while they opened and closed (2026-12-04). Such a pixel starts anew.
	// The 3 x 3 takes up what the two frames' different shifts do to the depth at an edge; a tenth either
	// way what a step of the camera does.
	uint zw, zh;
	DepthWas.GetDimensions(zw, zh);
	// Trial 15: whether the pixel itself shows the same depth as the frame before (see the range below).
	bool same = true;
	if (inside && zw == dw && zh == dh && dw > 0) {
		int2 zq = clamp(int2(before / size * float2(dw, dh)), 1, int2(dw, dh) - 2);
		float zc = DepthWas.Load(int3(zq, 0)).r;
		same = z >= zc * 0.9 && z <= zc * 1.1;
		float zlo = 1e9, zhi = 0;
		for (int y3 = -1; y3 <= 1; y3++) {
			for (int x3 = -1; x3 <= 1; x3++) {
				float zz = DepthWas.Load(int3(zq + int2(x3, y3), 0)).r;
				zlo = min(zlo, zz);
				zhi = max(zhi, zz);
			}
		}
		if (z < zlo * 0.9 || z > zhi * 1.1)
			inside = false;
		// Trial 14: and the other way round: every depth the frame before had round the place must still be
		// there in this frame's 5 x 5. A door's edge leaves each frame a strip one pixel wide next to where
		// the edge was: its own depth now (the corridor behind) was also among the old 3 x 3 there, so the
		// test above let it through, its kept colour (the edge) lay inside the hold's range, and every
		// frame's strip stayed as a line: a comb of lines behind an opening door, worse than before (the
		// owner, trial 13). The door's depth is gone from round such a pixel now; an edge that stands still
		// has both its depths in both frames and stays kept.
		int2 nq = clamp(int2(uv * float2(dw, dh)), 2, int2(dw, dh) - 3);
		float nlo = 1e9, nhi = 0;
		for (int y4 = -2; y4 <= 2; y4++) {
			for (int x4 = -2; x4 <= 2; x4++) {
				float zn = Depth.Load(int3(nq + int2(x4, y4), 0)).r;
				nlo = min(nlo, zn);
				nhi = max(nhi, zn);
			}
		}
		if (zlo < nlo * 0.9 || zhi > nhi * 1.1)
			inside = false;
	}
	// Trial 12: the hold's range also takes in the 3 x 3 of the frame before, at the place looked back to. A
	// line thinner than a pixel (the far end of a corridor: panel joints, a floor grate, a sign's letters) is
	// hit by one frame's shift and missed by the next; in a frame that misses it the range held no trace of
	// it, the kept line was thrown out, and it came back with the next hit: lines that flickered while
	// everything stood still (the owner on foot, 2026-12-04, trial 11). With both frames' ranges a line has
	// to be missed twice running to be dropped.
	// Trial 15: only where the pixel itself has the depth it had the frame before (and so for the kept range
	// below). Walking past a carrier's window, the window's frame crosses the stars behind it a pixel or two a
	// frame: too little for the depth tests above (the edge is still within this frame's 5 x 5), and the
	// pixel the frame has just left took the frame's colour into its range from the frame before, then kept
	// it there frame after frame: the frame's red strip stood in the black as a row of thin lines (the owner,
	// 2026-12-04, trial 13). A pixel that shows something else than a frame ago is held to this frame's range
	// alone. A line thinner than a pixel on a wall has the wall's depth and keeps both ranges.
	uint pw, ph;
	Prev.GetDimensions(pw, ph);
	// Trial 17: a face that slides in its own plane (a door's leaf, a lift's door) keeps its depth, so every
	// test above passes, and the kept picture of it is the paint that was at this place before: the leaf's
	// paint dragged out sideways while it opened (the owner, trial 16; their captures 18080, 19055 and 19438
	// of 2026-12-04, and a made-up leaf sliding over a recording). Elite hands out no picture of how things
	// move, so the slide is told from the colours: a pixel has changed when its colour now lies outside what
	// the 3 x 3 of the frame before showed round its place (a still edge under the frames' shifts stays inside
	// that; so does anything that moved under a pixel). A line thinner than a pixel that this frame hits and
	// the last one missed has changed too, but only one pixel wide; what slides two pixels or more a frame
	// changes in patches. So where a 2 x 2 block of pixels with this one in it has changed, the kept picture
	// is of something else: the pixel starts anew.
	if (inside && pw == w && ph == h && sw.x < 1.5) {
		int2 q5 = clamp(int2(before), 2, int2(w, h) - 3);
		float3 was[25];
		for (int y5 = 0; y5 < 5; y5++)
			for (int x5 = 0; x5 < 5; x5++)
				was[y5 * 5 + x5] = press(Prev.Load(int3(q5 + int2(x5 - 2, y5 - 2), 0)).rgb);
		uint l43, h43;
		RunLo.GetDimensions(l43, h43);
		bool atRest43 = l43 == w && h43 == h && length(before - pos.xy) < 0.25;
		float changed[9];
		for (int y6 = 0; y6 < 3; y6++) {
			for (int x6 = 0; x6 < 3; x6++) {
				float3 wl = 1, wh = 0;
				for (int y7 = 0; y7 < 3; y7++) {
					for (int x7 = 0; x7 < 3; x7++) {
						float3 c7 = was[(y6 + y7) * 5 + x6 + x7];
						wl = min(wl, c7);
						wh = max(wh, c7);
					}
				}
				float3 c6 = near9[y6 * 3 + x6];
				// Trial 43 (round 4, 2026-12-07): where the pixel has not moved, what the last eight frames showed there
				// counts as unchanged too (the kept range: the shift runs through eight places in eight frames). A dot
				// or an edge thinner than a pixel is bright under one shift and gone under the next: against the frame
				// before alone it counted as changed, the kept value was dropped and the frame shown as drawn: 40 to
				// 53 % of the still content crawling in the owner's hangar captures 37635 to 37637 (0.43.351).
				if (atRest43) {
					int3 r6 = int3(clamp(p.xy + int2(x6 - 1, y6 - 1), 0, int2(w, h) - 1), 0);
					wl = min(wl, RunLo.Load(r6).rgb);
					wh = max(wh, RunHi.Load(r6).rgb);
				}
				float3 out6 = max(c6 - wh, wl - c6);
				changed[y6 * 3 + x6] = max(out6.r, max(out6.g, out6.b)) > 0.02 ? 1 : 0;
			}
		}
		float block = max(max(changed[0] * changed[1] * changed[3], changed[1] * changed[2] * changed[5]),
		                  max(changed[3] * changed[6] * changed[7], changed[5] * changed[7] * changed[8])) * changed[4];
		if (block > 0.5)
			inside = false;
	}
	// 0.43.406: supercruise's speed dust, the white streaks passing the cockpit (the owner: "the lines are not straight
	// through but dotted", captures 142636 to 142638). Each frame draws a streak as a short solid stroke that jumps on along
	// its own path, with no depth and no way of its own: the kept range over eight frames (made for still hairlines) held
	// the whole path, old strokes stayed as dots, and the stroke of this frame came out faint. A pixel the dust's draw
	// brightened (or one of its 3 x 3, which the Lanczos read reaches) is shown as drawn and written with alpha 0.25; the
	// next frame reads that and starts the pixel anew, so nothing of a stroke is kept.
	bool dust = false;
	uint sw1, sh1, sw2, sh2;
	DustPre.GetDimensions(sw1, sh1);
	DustPost.GetDimensions(sw2, sh2);
	if (sw1 == w && sh1 == h && sw2 == w && sh2 == h) {
		float added = 0;
		for (int ys = -1; ys <= 1; ys++) {
			for (int xs = -1; xs <= 1; xs++) {
				int3 q8 = int3(clamp(p.xy + int2(xs, ys), 0, int2(w, h) - 1), 0);
				float3 more = press(DustPost.Load(q8).rgb) - press(DustPre.Load(q8).rgb);
				added = max(added, max(more.r, max(more.g, more.b)));
			}
		}
		dust = added > 0.004;
	}
	// 0.43.471: the streaks of Elite's line shader (edcas_taa_lines.hlsl marks them 0.25 in the hull's mask) jump outward 5 to
	// 12 px a frame like the dust: each old stroke stood beside the new one, torn in blocks (capture 238649).
	if (uw == w && uh == h && !dust) {
		for (int yl = -1; yl <= 1; yl++)
			for (int xl = -1; xl <= 1; xl++) {
				float mark = Hull.Load(int3(clamp(p.xy + int2(xl, yl), 0, int2(w, h) - 1), 0)).r;
				dust = dust || (mark > 0.1 && mark < 0.5);
			}
	}
	float wasA = History.Load(int3(clamp(int2(before), 0, int2(w, h) - 1), 0)).a;
	if (dust || (wasA > 0.1 && wasA < 0.5))
		inside = false;
	// Trial 38 (motion round 3, 2026-12-07): the weak marks (the block against the frame 8 back, unmoved) are
	// everywhere while the camera turns (99.9 % of the hangar's pixels near one in a pan of 1 px a frame), so the
	// widening by the frame before was off in every camera move and the hold to this frame's 3 x 3 alone cut thin
	// lines back to where this frame's shift drew them: they crawled. Where the camera moved the place, the weak
	// marks no longer turn it off (the strong marks, the depth and the changed-block tests still do).
	bool camMoved = length(before - pos.xy) >= 0.25;
	if (inside && same && (!rough || camMoved) && pw == w && ph == h) {
		int2 q = clamp(int2(before), 1, int2(w, h) - 2);
		for (int y2 = -1; y2 <= 1; y2++) {
			for (int x2 = -1; x2 <= 1; x2++) {
				float3 c2 = press(Prev.Load(int3(q + int2(x2, y2), 0)).rgb);
				lo = min(lo, c2);
				hi = max(hi, c2);
			}
		}
	}
	// Trial 13: where the pixel has not moved, the range is kept over the frames: each frame it gives up an
	// eighth of what the new frame no longer shows. The shift runs through eight places, so a line a fifth
	// of a pixel wide is hit in one or two frames of eight; with the two frames of trial 12 it was still
	// dropped and found again (the owner: three upright lines at the corridor's end still flickered). Kept
	// this way the range holds the line from one hit to the next, the kept picture settles on the line's
	// share of the pixel and stays there. The price: where something moves in front of a camera that stands
	// still, its trail takes a few frames longer to go. A pixel that moved starts anew from this frame's range.
	uint lw, lh;
	RunLo.GetDimensions(lw, lh);
	if (inside && same && !rough && lw == w && lh == h && length(before - pos.xy) < 0.25) {
		// Trial 14: only what is far off. A screen's face stands still and keeps its depth while what it
		// shows changes; with the range kept, the old content stayed for about eight frames (the owner: a
		// carrier's screens smeared while something moved on them, the player standing at them). Lines
		// thinner than a pixel are far away, a screen one works at is an arm's length off: the range is
		// kept in full from 10 m on and not at all under 3 m.
		float give = lerp(1, 0.125, saturate((metres - 3) / 7));
		lo = min(lo, lerp(RunLo.Load(p).rgb, lo, give));
		hi = max(hi, lerp(RunHi.Load(p).rgb, hi, give));
	}
	o1 = float4(lo, 1);
	o2 = float4(hi, 1);
	if (sw.y > 4.5 && sw.y < 5.5) {
		// y690 5: red where the kept picture is not used, green where the frame before's depth arrives,
		// blue where the kept range does.
		o0 = float4(inside ? 0 : 2, zw == dw && dw > 0 ? 0.3 : 0, lw == w ? 0.3 : 0, 1);
		return;
	}
	// Until 0.43.352 less of the kept picture where it had to be fetched from further away (0.95 down to 0.85 at 4 px).
	// 0.43.353 (trial 44a, round 5): the same share in motion as at rest. Up to 15 % of the new frame went in while the
	// camera moved, and a thin edge in the new frame jumps with its shift: in the owner's capture of a turn (30028, 18 px a
	// frame) 85 % of the pixels changing by over 8 of 255 had kept their value whole; holding 0.95 takes 36 % of them away.
	float share = kept.a > 0.5 && inside ? 0.95 : 0;
	// 0.43.371: the share falls from 0.95 to 0.85 as the place read leaves the pixel grid (a quarter pixel off and more):
	// a kept picture read between pixels every frame is resampled every frame, and the new frame's part keeps it true.
	float2 offGrid = frac(before - 0.5);
	offGrid = min(offGrid, 1 - offGrid);
	share *= lerp(1, 0.85 / 0.95, saturate(max(offGrid.x, offGrid.y) * 4));
	// 0.43.363: the near zone while the camera turns. The cockpit then moves neither with the camera nor with the
	// world: Elite's camera follows the ship's turn late, and the cockpit's pixels move an uneven part of the turn
	// (captures 45207 to 45209: a quarter to nine tenths of it, and off its direction by 1.4 pixels). No way found in
	// the picture hits that closely enough: a kept picture read a quarter to half a pixel off, held at 0.95 for some
	// twenty frames, puts the cockpit's edges where they are not and bends them (0.43.360 and 0.43.361 both, against
	// the frame as drawn: half the cockpit's patches moved over 0.25 px, the edges rougher; the user: "the form of it
	// changes weirdly"). So, by the camera's turn at this pixel in pixels a frame (rows 692 to 694), from TURN0 to
	// TURN1 smoothly: a block that rides with the camera (y 66) gives up its kept picture, and a block read at the full
	// look-back (y 64, right for a parked ship while the head turns) keeps it only where it fits this frame's 3 x 3 as
	// it is, without the clamp. Turning, the cockpit in flight shows the frame as drawn, never worse than the filter
	// off; at rest nothing changes (the weight is 0). 0.43.365: this is the fallback; where the ship's way holds, see below.
	bool fits = all(abs(clamp(kept.rgb, lo, hi) - kept.rgb) <= 0.02);
	if (near36 > 0 && r0.w > 0.5)
		share *= 1 - moving * (near36 == 2 || !fits ? 1 : 0);
	// 0.43.365: read along the ship's own way, the kept picture is in place; it is held to this frame's 3 x 3 like the world's,
	// and where it does not fit that as it is (lighting that changed as the ship turned against the sun, a part that moves
	// on its own, as the stick and throttle do) the pixel shows the frame as drawn: never worse than the filter off.
	// A kept value that still fits but differs from this frame by over SHADE (pressed, about 5 of 255) is lighting on its
	// way, not an edge's stair step: it takes at most SHADE_SHARE of the kept picture, so a highlight follows within two
	// frames (twin, capture 45208 from a clean start: the cockpit's changed highlights keep 26 % of their old value a frame,
	// the world's 94 %; the edges' roughness 0.130 against 0.126 without it, 0.150 for 0.43.363 and 0.163 for the frame
	// as drawn).
	// 0.43.426 (the owner: the beam along the window's lower edge, a near-horizontal edge, had hard 1-pixel stair steps
	// while the ship turned; captures 152420 to 152422: camera turn 4.7 px a frame, ship way held): a stair step is a
	// kept value that differs from this frame's sample, so the cap above took 0.7 of the kept picture away at every edge
	// pixel and the steps stayed at 0.19 px against 0.29 drawn and 0.06 at rest (tools taabeam.py). A kept value inside
	// this frame's 3 x 3 differs from the new sample by at most that range, so the threshold rises by SHADE_EDGE of it:
	// edges keep the kept picture, flat lit patches (range 0) behave as before. Steps 0.09 px, lighting follows as fast.
	if (ship) {
		share *= 1 - moving * (fits ? 0 : 1);
		float3 change = abs(kept.rgb - now);
		float3 spread = hi - lo;
		if (max(change.r, max(change.g, change.b)) > SHADE + SHADE_EDGE * max(spread.r, max(spread.g, spread.b)))
			share = min(share, lerp(share, SHADE_SHARE, moving));
	}
	// 0.43.429: a kept value takes no more of the mix than the frames in it are worth. Until now a pixel that started anew (just
	// uncovered, a changed block) kept 0.95 of its one frame as drawn at once: its edge's stair steps stood for some 40 frames.
	// With n frames in it the new one takes 1 / (n + 1), so after one run of the shift (8 frames) the edge is as smooth as it
	// gets, and at 20 the old 0.05 holds. The worth of a mix follows from its two parts (how the spread of a mean adds up): a value
	// whose share a rule above cut counts for less afterwards and settles again as fast.
	float n = countOf(wasA);
	share = min(share, n / (n + 1));
	float worth = share > 0 ? min(1 / ((1 - share) * (1 - share) + share * share / n), FULL) : 1;
	o0 = float4(unpress(lerp(now, clamp(kept.rgb, lo, hi), share)), dust ? 0.25 : 0.6 + 0.02 * worth);
}
