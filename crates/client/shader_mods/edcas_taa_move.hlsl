// EDCAS's temporal anti-aliasing (client 0.43.344, beta, off by default; README.md "Temporal anti-aliasing"): the marking pass before the filter.
// Taken over from the anti-aliasing trial's edcas_aa_trial_move.hlsl (ed-captures/aa-trial/addon23, addon24 since 0.43.345); the notes below
// name the trial step each part came with. Needs EDCAS's 3DMigoto build of 2026-12-07 or later (the camera's
// shift, rows 690 to 699); edcas.ini runs it only while the client's switch ($taa) is on.
// 2026-12-07 (client 0.43.345): a block that fits the frame before unmoved better than moved by the camera's turn is
// flagged (y 65) and compared unmoved. Docked on a rotating station's pad the camera turns with the station (the
// owner at Legions Point: about 0.001 rad a frame, 1 to 2 pixels), and everything in view turns with it: carried
// along by the turn every block was marked strongly and shown shifted, and the whole picture shook. See
// README.md "Temporal anti-aliasing", the docked-station entry.
// 0.43.347: that test is made against the kept picture (unshifted) instead of the frame before as drawn: in a plain
// camera pan a quarter of the blocks were flagged by the frames' different shifts and blurred (README.md, the
// motion entry of 2026-12-07; trial 34, ed-captures/aa-trial/addon34).
// 0.43.371 (2026-12-11): a block that fits neither the camera's place nor unmoved gets its own way, searched against
// the frame eight back (below, "0.43.371"): outside a station the station turns by itself, about half a pixel a frame,
// while the camera's rows say it stands, and the kept picture was read half a pixel off every frame (the main cause of
// "sharper with the filter off": fine detail 0.10 of the true picture, error 18.7 of 255 against 8.7 with it off).
// 0.43.349: in the near zone (under w690 metres, the cockpit rule) this pass now decides per block whether the scene
// rides with the camera (y 66) or moved by its turn (y 64), the same kept-picture test, and marks nothing there; the
// filter follows that instead of its per-pixel guess (trial 36, ed-captures/aa-trial/addon36).
// 0.43.361 searched a near block's own way in the picture (w 2); 0.43.363 took that out again (it bent the cockpit's
// edges, see edcas_taa.hlsl "0.43.363"): the near zone is back to trial 36's two codes. Move stays a pixel per block.
// TRIAL 23 (2026-12-07): no strong mark where the block equals the frame 8 back (see "Trial 23"
// below; a still carrier's thin lines flickered). TRIAL 22: the marking pass. A block whose pixels differ from the frame
// 8 back (drawn with this frame's shift, see "Trial 22" below) is marked weakly (z 0.5): the filter does not
// widen its hold there or next to it. Trial 21 compared with the frame before, which a still line thinner than
// a pixel never fits. No search for the way (since trial 21). One with 8 or more changed 2 x 2 patches
// is marked strongly (z 1): the filter shows the frame as it is there, next to it, and in weak blocks up to
// two blocks away. What follows describes trial 17 where it speaks of the way.
// Trial 17 (2026-12-04): how things moved on their own, found from the pictures. Elite hands out no picture of
// how things move; the filter knows the camera's turn and way only, so whatever slides while the camera rests
// (a door's leaf, a lift's door, a ship rolling past) was read back from where it is now, where a frame ago
// something else of it was: its paint was dragged out along its way (the owner's captures of two doors and a
// lift, 2026-12-04; the depth is the same before and after, so no depth test saw it).
// Here the picture is taken in blocks of 8 x 8 pixels. A block whose pixels still fit the frame before at the
// place the camera's move gives is left alone (nearly all of a frame: this pass then costs 32 reads a block).
// For one that does not, the frame before is searched for the place its pixels came from, up to 24 pixels
// away, and the way is written into the block's middle pixel (the target is the scene's size, only those
// pixels are written): x and y the way in pixels plus 32, z 1. The filter reads the kept picture from there.
Texture2D<float4> Now : register(t110);
// Trial 34: the kept picture (the filter's result of the frame before, unshifted), for the riding-with-the-camera test.
Texture2D<float4> History : register(t111);
Texture2D<float4> Depth : register(t112);
Texture2D<float4> Prev : register(t113);
Texture2D<float4> Old : register(t118);
// 0.43.371: this pass's own target of the frame before (a copy, ResourceEdcasTaaMoveWas), for the search's start
Texture2D<float4> MoveWas : register(t117);
Texture1D<float4> IniParams : register(t120);
// 0.43.409: the far world's own way past the camera (edcas_taa_planet.hlsl), added as the filter does.
Texture2D<float4> Planet : register(t124);
Texture2D<float4> HoleWay : register(t125);	// 0.43.446: a black hole's picture's own way, as the filter

Texture2D<float2> CloudDist : register(t126);	// 0.43.470: how far the clouds are, as the filter

#include "edcas_taa_cloud.hlsl"

float3 press(float3 c) { c = max(c, 0); return c / (1 + max(c.r, max(c.g, c.b))); }

static int2 size;

float fit(int2 c, int2 d)
{
	float sum = 0;
	for (int y = -3; y <= 3; y += 2) {
		for (int x = -3; x <= 3; x += 2) {
			int2 a = c + int2(x, y);
			float3 n = press(Now.Load(int3(a, 0)).rgb);
			float3 p = press(Prev.Load(int3(clamp(a + d, 0, size - 1), 0)).rgb);
			sum += dot(abs(n - p), 1);
		}
	}
	return sum / 16;
}

// Trial 34 (motion round, 2026-12-07): how well the block, read where it lies without this frame's shift, fits the
// kept picture at the place moved by `way` (pixels, between pixels too). The frames as drawn are each shifted
// otherwise by the dll, so between two of them the true way is the camera's move plus the change of the shift (up to
// 0.8 of a pixel); the kept picture and the unshifted read carry no shift, so only the camera's move is left.
float3 bilin(Texture2D<float4> t, float2 px)
{
	float2 f = px - 0.5;
	int2 i = int2(floor(f));
	float2 k = f - i;
	int2 a = clamp(i, 0, size - 1), b = clamp(i + 1, 0, size - 1);
	return lerp(lerp(press(t.Load(int3(a.x, a.y, 0)).rgb), press(t.Load(int3(b.x, a.y, 0)).rgb), k.x),
	            lerp(press(t.Load(int3(a.x, b.y, 0)).rgb), press(t.Load(int3(b.x, b.y, 0)).rgb), k.x), k.y);
}

// 0.43.412: a fast camera's acceptance test reads 16 of the 64 places (every second pixel each way)
float keptFitQ(int2 c, float2 shift, float2 way)
{
	float sum = 0;
	for (int y = -3; y < 4; y += 2) {
		for (int x = -3; x < 4; x += 2) {
			float2 a = c + int2(x, y) + 0.5;
			sum += dot(abs(bilin(Now, a + shift) - bilin(History, a + way)), 1);
		}
	}
	return sum / 16;
}

float keptFit(int2 c, float2 shift, float2 way)
{
	float sum = 0;
	for (int y = -4; y < 4; y++) {
		for (int x = -4; x < 4; x++) {
			float2 a = c + int2(x, y) + 0.5;
			sum += dot(abs(bilin(Now, a + shift) - bilin(History, a + way)), 1);
		}
	}
	return sum / 64;
}

// the own way's acceptance: the kept picture agrees with it at least as well as with the camera's place
bool keptOk(int2 c, float2 shift, float2 own, float2 cam, bool fast)
{
	if (fast)
		return keptFitQ(c, shift, own) <= keptFitQ(c, shift, cam);
	return keptFit(c, shift, own) <= keptFit(c, shift, cam);
}

// 0.43.371: the block's 16 x 16 surround in this frame, 32 places in a chequer of every second pixel (main() fills it
// once), and how far it is from the frame eight back moved by d whole pixels. That frame was drawn with this frame's
// shift (the dll's run of eight), so the shift does not enter the comparison; d is eight frames' way.
static float3 tap[32];
float sadOld(int2 c, int2 d)
{
	float s = 0;
	for (int ty = 0; ty < 8; ty++)
		for (int tx = 0; tx < 4; tx++)
			s += dot(abs(tap[ty * 4 + tx] - press(Old.Load(int3(c + int2(tx * 4 + (ty & 1) * 2, ty * 2) - 8 + d, 0)).rgb)), 1);
	return s / 32;
}

// 0.43.371: the dll's run of eight shifts (row 691.xy, in pixels), in its order: the index of this frame's shift picks
// which eighth of the blocks searches fully this frame (below)
static const float2 ROUND8[8] = { float2(0.375, 0.0556), float2(-0.4375, 0.3889), float2(0, -0.1667), float2(-0.25, 0.1667),
                                  float2(0.25, -0.3889), float2(-0.375, -0.0556), float2(0.125, 0.2778), float2(-0.125, -0.2778) };

void main(float4 at : SV_Position, out float4 o0 : SV_Target0)
{
	// 0.43.361: Move is an eighth of the scene each way, a pixel per block. Drawn over the scene's size with
	// all but each block's middle pixel thrown away, 63 of a wave's 64 lanes idled: this pass took 6.4 ms of
	// capture 45208 on the RX 6900 XT (the filter 0.9 ms).
	int2 ip = int2(at.xy) * 8 + 4;
	at.xy = ip + 0.5;
	o0 = float4(64, 64, 0, 1);
	float flag = 64;
	uint w, h, pw, ph;
	Now.GetDimensions(w, h);
	Prev.GetDimensions(pw, ph);
	size = int2(w, h);
	float4 sw = IniParams.Load(int2(690, 0));
	if (pw != w || ph != h || ip.x < 8 || ip.y < 8 || ip.x > int(w) - 9 || ip.y > int(h) - 9)
		return;
	// where the block was by the camera's move (as the filter: rows 695 to 698 with the depth)
	float2 uv = at.xy / float2(w, h);
	int2 base = 0;
	float2 way = 0;
	uint dw, dh;
	Depth.GetDimensions(dw, dh);
	float z = dw > 0 ? Depth.Load(int3(uv * float2(dw, dh), 0)).r : 0;
	float metres = z > 0 ? IniParams.Load(int2(699, 0)).x / z : 1e9;
	// the ship round the camera has its own rule in the filter (trial 36: this pass still tells it whether the block
	// rides with the camera, below, and marks nothing there)
	bool near = metres < sw.w;
	// 0.43.371: the block's depth for the look-back is the nearest of 16 places across it that is not the near zone,
	// so a block on a station's edge moves with the station and not with the stars behind it
	if (!near && dw > 0) {
		for (int yz = -3; yz <= 3; yz += 2)
			for (int xz = -3; xz <= 3; xz += 2) {
				float zz = Depth.Load(int3((at.xy + float2(xz, yz)) / float2(w, h) * float2(dw, dh), 0)).r;
				if (zz > z && IniParams.Load(int2(699, 0)).x / zz >= sw.w)
					z = zz;
			}
	}
	// 0.43.470: a block of cloud goes by the cloud's distance, as the filter's pixels
	if (!near && dw > 0)
		z = cloudDepth(uv, z, IniParams.Load(int2(699, 0)).x);
	metres = near ? metres : z > 0 ? IniParams.Load(int2(699, 0)).x / z : 1e9;
	if (sw.z > 1.5 && IniParams.Load(int2(694, 0)).w > 0.5 && dw > 0) {
		float4 c = float4(uv.x * 2 - 1, 1 - uv.y * 2, z, 1);
		float4 was = float4(dot(IniParams.Load(int2(695, 0)), c), dot(IniParams.Load(int2(696, 0)), c),
		                    dot(IniParams.Load(int2(697, 0)), c), dot(IniParams.Load(int2(698, 0)), c));
		if (z > 0 && IniParams.Load(int2(699, 0)).x / z > 1e5) {
			float4 pw = Planet.Load(int3(0, 0, 0));
			if (pw.w > 0.5)
				was.xyw += pw.xyz * z;
		}
		if (was.w <= 0)
			return;
		float2 uvWas = float2(was.x / was.w * 0.5 + 0.5, 0.5 - was.y / was.w * 0.5);
		way = uvWas * float2(w, h) - at.xy;
		uint qw, qh;
		HoleWay.GetDimensions(qw, qh);
		if (qw == w && qh == h && (z == 0 || metres > 1e5))
			way += HoleWay.Load(int3(at.xy, 0)).xy;
		base = int2(round(way));
	}
	// Trial 22: the weak mark (z 0.5; the filter does not widen its hold there). Against the frame before, a
	// still line thinner than a pixel reads as changed (the two frames are shifted differently) and so the
	// lines at a corridor's end blinked again (trial 21). The camera's shifts repeat every 8 frames: the
	// frame 8 back was drawn with this frame's shift, a still block is the same in both to the last line,
	// and a leaf creeping a tenth of a pixel a frame is nearly a pixel off.
	uint ow, oh;
	Old.GetDimensions(ow, oh);
	float older = 0;
	for (int yo = -3; yo <= 3; yo += 2)
		for (int xo = -3; xo <= 3; xo += 2)
			older += dot(abs(press(Now.Load(int3(ip + int2(xo, yo), 0)).rgb) - press(Old.Load(int3(ip + int2(xo, yo), 0)).rgb)), 1);
	// 0.43.371: the block's own way. Searched only off the near zone, with the camera's way under 4 pixels a frame (0.43.412; it was 1) and the
	// frame eight back of this size, 24 pixels clear of the picture's edge (the surround and the search stay inside).
	// Measured first: how well the surround fits the frame eight back at the camera's exact place (sCam); only a
	// block that does not fit there (over 0.004) is searched. Camera way under a quarter pixel a frame: every whole
	// pixel within 6 of the camera's place (13 x 13); up to a pixel a frame only one place, unmoved on the screen (a
	// station seen while the camera drifts with it). The best place is taken only if it fits clearly better than the camera's (0.7 of it) and the kept picture
	// agrees (keptFit, read with this frame's shift); then a parabola through it and its four neighbours places it
	// between pixels (at most half a pixel). The way per frame goes into Move.x and Move.w (x 64: none), flagged y 65,
	// and the filter reads the kept picture there. Up to 5.4k loads a block where it is searched.
	float ox = 64, oa = 1;
	bool own = false;
	// 0.43.412: the search also runs while the camera moves up to 4 px a frame (it was under 1), round the camera's place:
	// a station turning by itself seen while the camera pans (capture 26800: the camera 2.7 px a frame, the station 0.7 off
	// it) was read at the camera's place only. The picture's margin grows with the camera's eight-frame way.
	bool fast = dot(way, way) >= 1;
	int mg = 24 + int(ceil(8 * max(abs(way.x), abs(way.y))));
	if (!near && dot(way, way) < 16 && ow == w && oh == h && ip.x >= mg && ip.y >= mg && ip.x < int(w) - mg && ip.y < int(h) - mg) {
		for (int ty = 0; ty < 8; ty++)
			for (int tx = 0; tx < 4; tx++)
				tap[ty * 4 + tx] = press(Now.Load(int3(ip + int2(tx * 4 + (ty & 1) * 2, ty * 2) - 8, 0)).rgb);
		// the camera's own answer, at its exact place eight frames back
		float sCam = 0;
		for (int cy = 0; cy < 8; cy++)
			for (int cx = 0; cx < 4; cx++)
				sCam += dot(abs(tap[cy * 4 + cx] - bilin(Old, ip + int2(cx * 4 + (cy & 1) * 2, cy * 2) - 8 + 0.5 + 8 * way)), 1);
		sCam /= 32;
		if (sCam > 0.004) {
			float best = 1e9;
			int2 bd = 0;
			// a camera that stands or drifts (under a quarter pixel a frame): the whole search; faster: only "unmoved"
			int r = dot(way, way) < 0.0625 || fast ? 6 : 0;
			int2 c8 = r > 0 ? int2(round(8 * way)) : 0;
			bool tracked = false;
			// 0.43.371: the search starts where this block or one of its four neighbours found its own way in the frame
			// before (MoveWas), if one of those fits the frame eight back better than the camera's place. The 13 x 13
			// reaches 6 px over eight frames, 0.75 px a frame; a station's ring close by turns faster (offline at 1 and
			// 2 px a frame: error 14.4 and 15.8 of 255 without this, 6.2 and 5.9 with it). MoveWas is empty in the first
			// frame and after a size change: its size then does not fit and this step is left out.
			uint mw, mh;
			MoveWas.GetDimensions(mw, mh);
			if (r > 0 && mw * 8 == w && mh * 8 == h && ip.x >= 64 && ip.y >= 64 && ip.x < int(w) - 64 && ip.y < int(h) - 64) {
				float sBest = sadOld(ip, c8);
				tracked = false;
				static const int2 SIDE[5] = { int2(0, 0), int2(-1, 0), int2(1, 0), int2(0, -1), int2(0, 1) };
				for (int q = 0; q < 5; q++) {
					float4 mq = MoveWas.Load(int3(clamp((ip >> 3) + SIDE[q], 0, int2(mw, mh) - 1), 0));
					if (mq.x != 64 && max(abs(mq.x), abs(mq.w)) < 4) {
						int2 cq = int2(round(8 * float2(mq.x, mq.w)));
						float sq = sadOld(ip, cq);
						if (sq < sBest) {
							sBest = sq;
							c8 = cq;
							tracked = true;
						}
					}
				}
			}
			// 0.43.371: the whole 13 x 13 only for every eighth block a frame, ((bx + 3 by + j) & 7) == 0 with j the index of
			// this frame's shift in the dll's run, so each block searches fully once in eight frames; the others search
			// 5 x 5 round the place tracked from the frame before (their own or a neighbour's), or with nothing tracked
			// keep the camera's place. With all blocks searching fully the pass took 3.5 ms at 3440 x 1440 (RX 6900 XT,
			// capture 57586; 0.44 ms before); offline the error at 0.2 to 2 px a frame stays within 0.4 of 255 of that.
			if (r > 0) {
				float2 sx = IniParams.Load(int2(691, 0)).xy;
				int j8 = 0;
				for (int q8 = 1; q8 < 8; q8++)
					if (abs(ROUND8[q8].x - sx.x) < abs(ROUND8[j8].x - sx.x))
						j8 = q8;
				if ((((ip.x >> 3) + 3 * (ip.y >> 3) + j8) & 7) != 0)
					r = tracked ? 2 : 0;
			}
			// 0.43.412: the whole 13 x 13 of a fast camera in steps of two, then the eight places round the best at full step
			int st = fast && r > 2 ? 2 : 1;
			for (int dy = -r; dy <= r; dy += st)
				for (int dx = -r; dx <= r; dx += st) {
					float s = sadOld(ip, c8 + int2(dx, dy)) + 0.0005 * (abs(dx) + abs(dy));
					if (s < best) {
						best = s;
						bd = c8 + int2(dx, dy);
					}
				}
			if (st == 2) {
				int2 b0 = bd;
				for (int ey = -1; ey <= 1; ey++)
					for (int ex = -1; ex <= 1; ex++) {
						float s = sadOld(ip, b0 + int2(ex, ey)) + 0.0005 * (abs(b0.x + ex - c8.x) + abs(b0.y + ey - c8.y));
						if (s < best) {
							best = s;
							bd = b0 + int2(ex, ey);
						}
					}
			}
			uint kw, kh;
			History.GetDimensions(kw, kh);
			float4 mv8 = IniParams.Load(int2(691, 0));
			float2 sh8 = mv8.z > 0 ? mv8.xy * float2(w, h) / mv8.zw : 0;
			if (best < 0.7 * sCam && kw == w && kh == h && keptOk(ip, sh8, float2(bd) / 8, way, fast)) {
				float sc = sadOld(ip, bd);
				float sl = sadOld(ip, bd + int2(-1, 0)), sr = sadOld(ip, bd + int2(1, 0));
				float su = sadOld(ip, bd + int2(0, -1)), sd = sadOld(ip, bd + int2(0, 1));
				float2 off = float2(sl - sr, su - sd) / max(2 * (float2(max(sl, sr), max(su, sd)) - sc), 1e-5);
				// a place that fits already has no part of a pixel to find (a still picture: sc is nothing, and its two sides are uneven)
				off = sc > 0.004 ? clamp(off, -0.5, 0.5) : 0;
				way = (bd + off) / 8;
				base = int2(round(way));
				own = true;
				flag = 65;
				ox = way.x;
				oa = way.y;
				o0 = float4(ox, flag, 0, oa);
			}
		}
	}
	float still = fit(ip, base);
	// The scene riding with the camera (a rotating station's inside, seen from its pad): the block fits the frame
	// before where it is better than where the camera's turn puts it. Then it is compared there, and the filter
	// is told (y 65) to read the kept picture there. Stars and the far side seen through the station's slot move
	// by the turn and keep the moved place.
	if (any(base != 0) && !own) {
		float stay = fit(ip, 0);
		// Trial 34: decided against the kept picture, unshifted. The frame before as drawn fitted unmoved as well as
		// moved on many blocks of a plain lens pan (the shift's change is as large as a slow pan's step): 27 % of
		// the test hangar's blocks were flagged, read their kept picture a pixel off, and the thin ceiling grid was
		// blurred away (error to the still picture 4.0 of 255 at a pixel a frame). Before the first kept picture
		// the old test stands.
		uint hw, hh;
		History.GetDimensions(hw, hh);
		float4 moved = IniParams.Load(int2(691, 0));
		float2 shift = moved.z > 0 ? moved.xy * float2(w, h) / moved.zw : 0;
		// Trial 36 (motion round 2, 2026-12-07): the near zone too. In a ship parked in a hangar (captures 30301 to
		// 30303) 56 % of the picture is nearer than w690 (30 m), the hangar included. The filter's own guess there
		// (both places, per pixel, by how far each kept colour lies outside this frame's 3 x 3) flips from pixel to
		// pixel; the block's fit to the kept picture does not. y 66: near and riding, y 64: near and moved; no marks.
		if (near) {
			if (hw == w && hh == h)
				o0 = float4(64, keptFit(ip, shift, 0) < keptFit(ip, shift, way) ? 66 : 64, 0, 1);
			return;
		}
		bool ride = hw == w && hh == h ? keptFit(ip, shift, 0) < keptFit(ip, shift, way) : stay < still;
		if (ride) {
			still = stay;
			base = 0;
			flag = 65;
			o0 = float4(ox, flag, 0, oa);
		}
	}
	if (near)
		return;
	if (ow != w || oh != h || older / 16 >= 0.02)
		o0 = float4(ox, flag, 0.5, oa);
	// what the frames' different shifts do to a still block stays under this
	if (still < 0.02)
		return;
	// A still block can fit badly too: a line thinner than a pixel is hit by one frame's shift and missed by
	// the next, and a place a little along the line then fits better by chance (the first tries: ways found
	// along the lamp strips and grilles of a hangar in which nothing moved, and the kept picture trembled
	// there). So the block is searched only if it holds patches that changed: a pixel has changed when its
	// colour lies outside what the 3 x 3 of the frame before showed round its place (a still edge stays
	// inside that under any shift), and a missed line changes pixels one wide, a slide of two pixels or more
	// whole patches: 2 x 2 pixels that all changed are counted, and four such are asked for.
	float3 was[100];
	for (int yw = 0; yw < 10; yw++)
		for (int xw = 0; xw < 10; xw++)
			was[yw * 10 + xw] = press(Prev.Load(int3(clamp(ip + base + int2(xw - 5, yw - 5), 0, size - 1), 0)).rgb);
	float moved[64];
	for (int yc = 0; yc < 8; yc++) {
		for (int xc = 0; xc < 8; xc++) {
			float3 n = press(Now.Load(int3(ip + int2(xc - 4, yc - 4), 0)).rgb);
			float3 lo = 1, hi = 0;
			for (int yn = 0; yn < 3; yn++) {
				for (int xn = 0; xn < 3; xn++) {
					float3 c = was[(yc + yn) * 10 + xc + xn];
					lo = min(lo, c);
					hi = max(hi, c);
				}
			}
			float3 off = max(n - hi, lo - n);
			moved[yc * 8 + xc] = max(off.r, max(off.g, off.b)) > 0.02 ? 1 : 0;
		}
	}
	float patches = 0;
	for (int yp = 0; yp < 7; yp++)
		for (int xp = 0; xp < 7; xp++)
			patches += moved[yp * 8 + xp] * moved[yp * 8 + xp + 1] * moved[yp * 8 + xp + 8] * moved[yp * 8 + xp + 9];
	// Trial 23: a block that is the same as the frame 8 back (drawn with this frame's shift) to the last bit is
	// not marked strongly. The owner's fleet carrier at rest flickered (captures ed_frame23547, 24312, 27878):
	// thin dark lines on its deck, hit by one frame's shift and missed by the next, changed whole 2 x 2 patches
	// against the frame before; 166 to 266 blocks a frame were marked strongly and shown as drawn, the others
	// filtered, and the marked blocks were others in each frame. Against the frame 8 back those blocks are
	// equal (mean of the pixels' largest channel difference 0 at the median and the 90th percentile). A door
	// leaf in motion is not: under 0.001 for 0.5 % of door1's strong blocks. Looser tests let the door's slow
	// middle part through (4 changed patches against the frame 8 back, or the 16-point test above: door1 frame
	// 48, old edges left as stripes). With the camera moving the frame 8 back is another view: marked as before.
	if (patches < 7.5)
		return;
	if (ow == w && oh == h) {
		float same = 0;
		for (int yd = -4; yd < 4; yd++)
			for (int xd = -4; xd < 4; xd++) {
				float3 e = abs(press(Now.Load(int3(ip + int2(xd, yd), 0)).rgb) - press(Old.Load(int3(ip + int2(xd, yd), 0)).rgb));
				same += max(e.r, max(e.g, e.b));
			}
		if (same / 64 < 0.001)
			return;
	}
	// trial 19: no search for the way; the block is marked as moving and the filter shows the frame as it is
	// 0.43.475: only where this block or one up to three blocks away was marked the frame before (z over 0.55);
	// a first mark stays a candidate (z 0.6, weak to the filter). Plants seen from a landed or low-flying ship
	// were marked in scattered blocks that were others in every frame (523281: 462 marks, 4 of them next to one of
	// 523280's), and each showed the frame unfiltered for a frame: they blinked (captures 313610 to 313612, 523279
	// to 523281). A door or a ship that slides is marked frame after frame round the same place. Made-up clips over
	// the captured pictures (a leaf of 6 px a frame, a ship of 4 and 16): the leaf's error 8.1 of 255, 8.7 with this,
	// 15.6 without any mark; a leaf of 2 px a frame was marked in single blocks, as the plants, and loses the little
	// the marks did for it (trail 13.9 to 15.1).
	float mark = 0.6;
	uint qw, qh;
	MoveWas.GetDimensions(qw, qh);
	if (qw * 8 == w && qh * 8 == h)
		for (int py = -3; py <= 3; py++)
			for (int px = -3; px <= 3; px++)
				if (MoveWas.Load(int3(clamp((ip >> 3) + int2(px, py), 0, int2(qw, qh) - 1), 0)).z > 0.55)
					mark = 1;
	o0 = float4(ox, flag, mark, oa);
}
