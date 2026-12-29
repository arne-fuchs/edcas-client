// Aurora, from Cloudwright, Copyright 2026 SamElTourist,
// Apache License 2.0. Give auroraNight() the pass's Ray and add what it returns behind the clouds.
//
// Taken into EDCAS in client 0.43.505 with other rows, the ring's place and the magnetic pole from the client
// (which planets have one: crates/client/src/aurora.rs; the science: AURORA-RESEARCH.md).
//
// Rows (aurora.rs):
//   x614 the brightness (0 = none), y614 z614 the curtains' foot and top over the ground (m), w614 the
//   seed of the pattern and of the way the magnetic pole leans; x y z of 615, 616, 617 the colours of the
//   foot, the top and the lower fringe; w615 how far from the magnetic pole the ring's middle lies, w616
//   its half width, w617 how far the magnetic pole leans from the spin axis (all degrees). The clock is
//   z515 (seconds).
//
// The curtains are sheets standing on the ground's normal: their pattern is taken on the unit sphere
// alone, so it is the same at every height in the layer. They run round the magnetic pole one behind
// the other, bent and folded by noise: a curtain stands where auroraFold is a whole number. A ray
// marches the layer between the two spheres, up to the ray's ground or the planet, and each step adds
// the exact light of the sheets between its two ends, so none is missed or grainy.

#define AURORA_STEPS 26
// The curtains' spacing over the height of their foot. 1.5 until 2026-12-26: with Earth's foot (102 km) the curtains
// stood 153 km apart and the rays, which are fractions of a spacing, fell under a march step and were filtered
// out: a smooth violet cloud (four raters: 5 6 6 6). Tried live at 0.6, 0.3 and 0.15 (target/sheets/n26/sp.jpg):
// 0.3 gives folded curtains with rays (7 7 6 7), 0.15 an even row of stripes.
#define AURORA_SPACING 0.3
// The scale of the great patches, m, and the speed of the rays and bright spots along the curtains, m/s.
#define AURORA_PATCH_M 70000.0
#define AURORA_RUN_MS 1500.0
// The light of the curtains and of the high glow.
#define AURORA_LOW 0.4
#define AURORA_HIGH 0.25

float3 auroraHash3(float s)
{
	return frac(sin(float3(s * 12.9898, s * 78.233, s * 37.719)) * 43758.5453) * 2 - 1;
}

float nightHash(float s)
{
	return frac(sin(s * 12.9898 + 4.1414) * 43758.5453);
}

// The ray's stretch [t0, t1] inside the sphere of radius r round the planet's centre; false if none ahead.
bool auroraSphere(float3 cam, float3 dir, float r, out float t0, out float t1)
{
	float b = dot(cam, dir), c = dot(cam, cam) - r * r, disc = b * b - c;
	t0 = 0;
	t1 = 0;
	if (disc <= 0)
		return false;
	float root = sqrt(disc);
	t0 = -b - root;
	t1 = -b + root;
	return t1 > 0;
}

// What the night sky's parts share: the frame, the clock, the aurora's rows.
struct NightSky {
	float mPerUnit, rPlanet;
	float3 cam, sun, up;
	float t;
	float4 p;          // row 614
	float r0, r1;      // the aurora's foot and top, atmosphere radii
	float3 axis, low, high, fringe, offset;
	float ring, half;  // the ring's middle from the magnetic pole and its half width, radians
	float scale;       // the great patches' scale
	float k;           // curtains from the centre to the ground: a unit vector times k is in spacings
	float active;      // 0 a quiet arc, 1 a strong aurora with folds, curls and rays
	float3x3 along;    // the planet's frame turning slowly round the magnetic axis: what runs along the curtains
};

NightSky nightSky()
{
	NightSky s;
	s.mPerUnit = cb1[31].w * 1000;
	s.rPlanet = cb1[31].z / cb1[31].w;
	s.cam = cb1[3].xyz;
	s.sun = -cb1[4].xyz;
	s.up = normalize(s.cam);
	s.t = IniParams.Load(int2(515, 0)).z;
	s.p = IniParams.Load(int2(614, 0));
	s.r0 = s.rPlanet + s.p.y / s.mPerUnit;
	s.r1 = s.rPlanet + s.p.z / s.mPerUnit;
	float4 low = IniParams.Load(int2(615, 0)), high = IniParams.Load(int2(616, 0)), fringe = IniParams.Load(int2(617, 0));
	// The magnetic pole leans from the spin axis (the frame's y, README-ELITE.md) by w617, towards a side the seed gives.
	float lean = radians(fringe.w), side = 6.28318 * nightHash(s.p.w + 0.37);
	s.axis = float3(sin(lean) * cos(side), cos(lean), sin(lean) * sin(side));
	s.low = low.xyz;
	s.high = high.xyz;
	s.fringe = fringe.xyz;
	s.ring = radians(low.w);
	s.half = radians(max(high.w, 0.5));
	s.scale = s.rPlanet * s.mPerUnit / AURORA_PATCH_M;
	s.offset = auroraHash3(s.p.w) * 50;
	float spacing = max(AURORA_SPACING * s.p.y, 1000);
	s.k = s.rPlanet * s.mPerUnit / spacing;
	s.active = smoothstep(0.3, 0.95, s.p.x);
	float turn = s.t * AURORA_RUN_MS / max(s.rPlanet * s.mPerUnit, 1), c = cos(turn), d = sin(turn);
	float3 a = s.axis, b = a * (1 - c);
	s.along = float3x3(a.x * b + float3(c, -d * a.z, d * a.y), a.y * b + float3(d * a.z, c, -d * a.x), a.z * b + float3(-d * a.y, d * a.x, c));
	return s;
}

// The night factor at the point `u` (unit, from the centre): the sunlit air outshines what glows.
float nightAt(NightSky s, float3 u)
{
	return 1 - smoothstep(-0.2, 0.05, dot(u, s.sun));
}

// Where the ray ends short of the sky: the ray's ground, or the planet's sphere (or a ray
// below the horizon meets the far side's aurora wherever the depth buffer holds no terrain). 1e30 for none.
float skyEnd(NightSky s, Ray ray)
{
	float end = ray.ground >= 0 ? ray.ground : 1e30;
	float g0, g1;
	if (auroraSphere(s.cam, ray.dir, s.rPlanet * 0.999, g0, g1) && g0 > 0)
		end = min(end, g0);
	return end;
}

// Smooth noise, 0 to 1, a value at each whole point. The values come from whole numbers: noise() of
// edcas_noise.hlsl rounds differently from one cell to the next this far from 0, which cut the rays
// with hard upright edges.
float auroraNoise(float3 x)
{
	float3 i = floor(x), f = x - i;
	f = f * f * (3 - 2 * f);
	uint3 c = asuint(int3(i)) * uint3(0x8da6b343, 0xd8163841, 0xcb1ab31f);
	uint4 h = c.x + c.y + c.z + uint4(0, 0x8da6b343, 0xd8163841, 0x65bceb84);
	uint4 g = h + 0xcb1ab31f;
	h = (h ^ (h >> 15)) * 0x2c1b3c6d;
	g = (g ^ (g >> 15)) * 0x2c1b3c6d;
	h = (h ^ (h >> 12)) * 0x297a2d39;
	g = (g ^ (g >> 12)) * 0x297a2d39;
	float4 v = lerp(float4(h >> 8), float4(g >> 8), f.z);
	float2 w = lerp(v.xz, v.yw, f.x);
	return lerp(w.x, w.y, f.y) / 16777216.0;
}

// Where `u` (unit) lies among the curtains, in spacings: whole numbers are the curtains. `stepQ` is how
// long a step is, in spacings: folds too small for it are left out. A weak aurora is a plain arc, a strong
// one folds and curls.
float auroraFold(NightSky s, float3 u, float stepQ)
{
	float fine = 1 - smoothstep(0.02, 0.07, stepQ);
	float3 q = u * s.k + s.offset;
	float bend = auroraNoise(q * 0.31 + float3(0, s.t * 0.0015, 0)) - 0.5;
	float3 q1 = q * 0.93 + float3(s.t * 0.006, 0, 0);
	float wave = auroraNoise(q1) - 0.5;
	// The folds lean over along the wave, as cloth does.
	float fold = auroraNoise(q * 2.3 + wave * float3(2.1, -1.7, 1.9) + float3(0, 0, s.t * 0.02)) - 0.5;
	float curl = 0;
	[branch] if (fine > 0)
		curl = (auroraNoise(q * 6.7 + fold * float3(-2.3, 2.7, 1.8) - float3(0, s.t * 0.05, 0)) - 0.5) * fine;
	return acos(clamp(dot(u, s.axis), -1, 1)) * s.k + 1.8 * bend + lerp(0.5, 1, s.active) * wave + lerp(0.12, 0.6, s.active) * fold + 0.1 * s.active * curl;
}

// How much of the aurora stands over `u`: the rings round the two magnetic poles, `ring` from the pole and
// `half` to each side of that (Earth's: 20 degrees off, some 4 to each side), fading out over as much again,
// at night.
float auroraOval(NightSky s, float3 u)
{
	float off = abs(acos(clamp(abs(dot(u, s.axis)), 0, 1)) - s.ring);
	return (1 - smoothstep(s.half, 2 * s.half, off)) * nightAt(s, u);
}

// Great patches that brighten and fade over minutes; from orbit (`far` 1) their ends taper over a longer way.
float auroraPatch(NightSky s, float3 u, float far)
{
	return smoothstep(0.35 - 0.2 * far, 0.75 + 0.15 * far, noise((u * s.scale + s.offset) * 0.07 + float3(0, s.t * 0.004, 0)));
}

// Brighter spots running along the curtains.
float auroraSpot(NightSky s, float3 u)
{
	float spot = auroraNoise(mul(s.along, u) * s.k * 0.8 + s.offset);
	return 0.3 + 2.8 * spot * spot;
}

// The high colour inside the curtains by height: it takes over from the low one half way up.
float auroraRise(float h)
{
	return smoothstep(0.1, 0.42, h) * (1 - smoothstep(0.5, 1, h));
}

// The free high glow by height: nothing at the foot, a long fade to nothing at the top.
float auroraHigh(float h)
{
	return smoothstep(0.1, 0.5, h) * pow(saturate(1 - h), 1.4);
}

// The light of the thin sheets summed from far before to `x` (auroraFold): the integral of
// 1 / (1 + a a sin^2(pi x)), a sheet of half width 1 / (pi a) at each whole number.
float auroraSheets(float x, float a)
{
	float n = sqrt(1 + a * a), whole = floor(x + 0.5);
	return (whole + atan(n * tan(3.14159 * clamp(x - whole, -0.4999, 0.4999))) / 3.14159) / n;
}

// The sheets' mean light over a stretch from `x0` to `x1`.
float auroraSheet(float x0, float x1, float a)
{
	float d = x1 - x0, wave = sin(3.14159 * 0.5 * (x0 + x1));
	return abs(d) > 0.002 ? (auroraSheets(x1, a) - auroraSheets(x0, a)) / d : 1 / (1 + a * a * wave * wave);
}

// How bright the curtain numbered `n` is now: one or two stand out, and over minutes others take over.
float auroraCurtain(NightSky s, float n)
{
	float b = auroraNoise(float3(n, s.t * 0.008 + 0.61 * n, 0));
	// 0.12 + 3.2 b^3 let one curtain stand 27 times over the dimmest: a nearly white slab beside faint ones
	// (four raters of four, the running game, 2026-12-26).
	return 0.2 + 2.0 * b * b * b;
}

// The band the curtains run together into, seen edge on from high up: its light where the ray passes `h` up
// the layer (below 0 under its foot) over `u` (unit), through `depth` of it. The low colour at the foot, the
// high one over most of it, broad soft rays, all worked out once a pixel, so nothing in it is grainy.
float3 auroraBand(NightSky s, float3 u, float h, float depth)
{
	float3 q = mul(s.along, u) * s.k + s.offset;
	float broad = auroraNoise(q * 1.1), fine = auroraNoise(q * 3.1 + 11.3), thin = auroraNoise(q * 7.9 + 5.7);
	float ray = 0.5 * broad + 0.33 * fine + 0.17 * thin;
	float tall = h / (0.82 + 0.36 * ray), up = max(tall, 0);
	float3 colour = 0.8 * s.low * smoothstep(-0.35, 0.05, h) * exp(-pow(up * 2.9, 1.2))
	              + 0.85 * s.high * smoothstep(-0.25, 0.25, tall) * (1 - smoothstep(0.25, 1.1, tall));
	return colour * (0.32 + 1.6 * ray * ray) * (1 - exp(-0.3 * depth));
}

// The aurora's light along the ray, on the pass's scale (1 a white surface in full sunlight). From the
// ground it is curtains, sharpest at the foot, which turn from the low colour to the high one as they
// rise, under a faint smooth glow of the high colour. The higher the camera and the further the curtain,
// the softer it is, and seen edge on from orbit they are one thick band.
float3 aurora(NightSky s, Ray ray)
{
	if (s.p.x <= 0 || s.r1 <= s.r0)
		return 0;
	// A pixel's angle, for the rays too fine to draw.
	float pixelAngle = 0.5 * (length(ddx(ray.dir)) + length(ddy(ray.dir)));
	float3 cam = s.cam, dir = ray.dir;
	float a0, a1, b0, b1;
	if (!auroraSphere(cam, dir, s.r1, a0, a1))
		return 0;
	float tStart = max(a0, 0), tEnd = min(a1, skyEnd(s, ray));
	// The part inside the foot's sphere is dark: from under it the ray starts where it leaves it; from
	// above, past the planet's edge, it leaves the layer below and comes up into it again behind, and
	// each of the two stretches gets half the steps.
	float2 from = tStart, to = tEnd;
	bool two = false;
	if (auroraSphere(cam, dir, s.r0, b0, b1)) {
		if (b0 <= 0)
			from.x = max(tStart, b1);
		else {
			two = b1 < tEnd;
			from.y = b1;
			to.x = min(tEnd, b0);
		}
	}
	if (to.x <= from.x)
		return 0;
	float far = smoothstep(0.2, 2.2, (length(cam) - s.rPlanet) / (s.r0 - s.rPlanet));
	float perSpacing = s.k / s.rPlanet;
	// How high up the layer the ray's lowest point is, and how much of what it sees is the band.
	float lowH = (length(cam + dir * max(-dot(cam, dir), 0)) - s.r0) / (s.r1 - s.r0);
	// How edge on the layer is seen: the ray's way through it over its depth.
	// Against the longest way there is on this planet: the smaller it is, the shorter.
	float longest = 2 * sqrt(max(s.r1 * s.r1 - s.r0 * s.r0, 0)) / (s.r1 - s.r0);
	float edgeOn = smoothstep(0.223 * longest, 0.595 * longest, (to.x - from.x + (two ? to.y - from.y : 0)) / (s.r1 - s.r0));
	float band = smoothstep(1, 2.4, (length(cam) - s.rPlanet) / (s.r0 - s.rPlanet)) * edgeOn * lerp(0.7, 1, smoothstep(-0.35, 0, lowH));
	int steps = two ? AURORA_STEPS / 2 : AURORA_STEPS;
	float jitter = frac(sin(dot(float2(ray.pixel), float2(12.9898, 78.233))) * 43758.5453) - 0.5;
	float3 low = 0;
	float high = 0, depth = 0;
	float x0 = 0, h0 = 0, t0 = 0;
	bool have = false;
	[loop] for (int i = 0; i < (two ? AURORA_STEPS + 2 : AURORA_STEPS + 1); i++) {
		bool behind = i > steps;
		int k = behind ? i - steps - 1 : i;
		if (k == 0)
			have = false;
		float start = behind ? from.y : from.x, dt = ((behind ? to.y : to.x) - start) / steps;
		float stepQ = dt * perSpacing;         // a step in spacings
		// The steps are shifted from pixel to pixel, or they show as ripples where a fold turns.
		float t = start + dt * (k + (k > 0 && k < steps ? jitter * (k == 1 ? 0.5 : 1) * (1 - 0.7 * far) : 0));
		float3 at = cam + dir * t;
		float r = length(at);
		float3 u = at / r;
		float h = saturate((r - s.r0) / (s.r1 - s.r0));
		float on = auroraOval(s, u);
		on *= on > 0.001 ? auroraPatch(s, u, far) : 0;
		if (on <= 0.001) {
			have = false;
			continue;
		}
		depth += on * dt;
		if (band > 0.995)
			continue;
		float x = auroraFold(s, u, stepQ);
		if (have) {
			float d = x - x0, mid = 0.5 * (x + x0), hm = 0.5 * (h + h0), part = on * (t - t0);
			float wave = sin(3.14159 * mid);
			// The high glow gathers loosely over the curtains.
			high += auroraHigh(hm) * lerp(1.7 / (1 + 4 * wave * wave), 1, far) * part;
			// Broader sheets and a softer foot far off and from high up.
			float soft = (1 + 0.1 * t * perSpacing) * (1 + 2 * far);
			float a = max(lerp(8, 17, s.active) / soft, 1), cut = 4 / (31 + a * a);
			float sheet = auroraSheet(x0, x, a) - cut;
			// The faint light between and round the curtains.
			float3 light = 0.08 * (1 - 0.8 * far) / (1 + 4 * wave * wave) * s.low * smoothstep(0, 0.12, hm) * exp(-hm * 4.5);
			float3 uc = u;
			[branch] if (sheet > 0) {
				// Where in the step the sheet stands: a first guess, the fold there, and again in the half it is in.
				float n = round(mid), show = saturate(sheet / cut);
				float w = clamp((n - mid) * d / (d * d + 0.0004) + 0.5, 0.05, 0.95);
				float v = w;
				[branch] if (a > 3) {
					float tm = lerp(t0, t, w), xm = auroraFold(s, normalize(cam + dir * tm), stepQ);
					sheet = w * auroraSheet(x0, xm, a) + (1 - w) * auroraSheet(xm, x, a);
					// A curve through the three folds gives the place and the slope there: straight lines alone left ripples.
					float s1 = (xm - x0) / w, s2 = (x - xm) / (1 - w), bow = s2 - s1;
					bool first = (n - x0) * (n - xm) < 0;
					float chord = first ? s1 : s2;
					v = first ? (n - x0) * s1 / (s1 * s1 + 1e-4) : w + (n - xm) * s2 / (s2 * s2 + 1e-4);
					float slope = s1 + bow * (2 * v - w);
					v -= (x0 + s1 * v + bow * v * (v - w) - n) * slope / (slope * slope + 1e-3);
					slope = s1 + bow * (2 * v - w);
					float past = saturate(20 * max(-v, v - 1));
					sheet *= lerp(clamp((abs(chord) + 0.02) / (abs(slope) + 0.02), 0.6, 1.6), 1, past);
					// Out of the plain sheet above without a step.
					sheet = max(sheet - cut * saturate(4 - a), 0);
				}
				// Where the sheet is only grazed, its light lies a little way in from the step's end.
				float in0 = min(0.5, 0.45 / (a * max(abs(d), 1e-5)));
				v = clamp(v, in0, 1 - in0);
				float tc = lerp(t0, t, v);
				float3 atc = cam + dir * tc;
				float rc = length(atc);
				float hc = saturate((rc - s.r0) / (s.r1 - s.r0));
				uc = atc / rc;
				// How far the ray runs inside it, and a pixel's width there.
				float inside = stepQ * min(1, 1.3 / (a * max(abs(d), 1e-5))) + tc * pixelAngle * perSpacing;
				// The rays: fine stripes along the sheet, each with its own height; none in a quiet arc or from orbit.
				float3 q = mul(s.along, uc) * s.k + s.offset;
				float rayed = (0.15 + 0.85 * s.active) * (1 - 0.7 * far);
				float broad = 0.5, thin = 0.5;
				[branch] if (rayed > 0) {
					broad = lerp(0.5, auroraNoise(q * 12), rayed / (1 + pow(inside * 12, 2)));
					thin = lerp(0.5, auroraNoise(q * 43), rayed / (1 + pow(inside * 43, 2)));
				}
				float rays = (0.45 + 1.8 * broad * broad) * (0.35 + 1.3 * thin);
				float tall = hc * (1 + 0.5 * far) / (0.5 + 0.7 * broad + 0.3 * thin);
				// Up the curtain: sharp and bright at the foot, a long soft fade above into the
				// high colour; at the very foot of a strong
				// one the fringe.
				float foot = 0.05 * min(soft, 4);
				float3 colour = s.low * smoothstep(0, foot, hc) * (0.9 * exp(-tall * 12) + 0.5 * exp(-pow(tall * 3.2, 1.5)))
				              + 0.33 * (1 - 0.75 * far) * s.high * auroraRise(tall)
				              + 0.6 * s.active * s.fringe * smoothstep(0, 0.5 * foot, hc) * exp(-hc * 28);
				light += colour * rays * sheet * show * AURORA_LOW * a * lerp(auroraCurtain(s, n), 1.6, 0.6 * far);
			}
			light *= auroraSpot(s, uc);
			low += light * part;
		}
		have = true;
		x0 = x;
		h0 = h;
		t0 = t;
	}
	// Per unit of the layer's depth, so a thicker layer isn't brighter as seen straight up.
	low *= (1 - 0.3 * far) / (s.r1 - s.r0);
	high *= AURORA_HIGH * (1 - far) / (s.r1 - s.r0);
	// Too faint a glow doesn't show, so the open sky stays black.
	high *= high / (high + 0.05);
	// Bright parts level off, mostly by their brightest colour, so they pale a little but keep their hue;
	// the high glow stays dimmer and steps back behind bright curtains. 
	float most = max(low.r, max(low.g, low.b)), level = 1 - exp(-most);
	float3 light = lerp(low * (level / max(most, 1e-6)), 1 - exp(-low), 0.15);
	light += s.high * 0.62 * (1 - exp(-high)) * (1 - 0.85 * level);
	[branch] if (band > 0) {
		// The edge of the planet this way, one place for the whole height of the band, so its rays stand upright.
		float3 ahead = dir - dot(dir, s.up) * s.up;
		float c = min(s.r0 / length(cam), 1);
		float3 edge = c * s.up + sqrt(1 - c * c) * ahead / max(length(ahead), 1e-6);
		light = lerp(light, auroraBand(s, edge, lowH, depth / (s.r1 - s.r0)), band);
	}
	return s.p.x * 0.6 * light;
}

// The aurora's light falling on the ground round the camera: its glow sampled over the sky above
// (straight up and a ring at 40 degrees), broad, so the light swells and dims with the curtains.
float3 auroraSkyLight(NightSky s, float3 normal)
{
	if (s.p.x <= 0 || s.r1 <= s.r0)
		return 0;
	float3 east = normalize(cross(s.up, abs(s.up.y) < 0.9 ? float3(0, 1, 0) : float3(1, 0, 0)));
	float3 north = cross(east, s.up);
	float sum = 0;
	float hMid = 0.15;
	float rMid = lerp(s.r0, s.r1, hMid);
	[unroll] for (int i = 0; i < 7; i++) {
		float3 d = s.up;
		if (i > 0) {
			float a = i * 1.0472;
			d = normalize(s.up + 0.84 * (cos(a) * east + sin(a) * north));
		}
		float t0, t1;
		auroraSphere(s.cam, d, rMid, t0, t1);
		float3 u = normalize(s.cam + d * t1);
		float on = auroraOval(s, u);
		if (on > 0.001) {
			float wave = sin(3.14159 * auroraFold(s, u, 0.1));
			sum += on * auroraPatch(s, u, 0) * auroraSpot(s, u) / (1 + 6 * wave * wave) * saturate(dot(normal, d));
		}
	}
	float3 colour = s.low * exp(-hMid * 3.5) + 0.5 * s.fringe * exp(-hMid * 22);
	return s.p.x * colour * sum * 3.2 / 7;
}

// What the cloud pass calls: `behind` the aurora along the ray (light without alpha), `inFront` how much
// of it lies before the clouds (0 from below, 1 from above its foot), `onLand` its light on a surface
// facing `normal`, times the surface's colour; near the ground only.
void auroraNight(Ray ray, float3 normal, out float3 behind, out float inFront, out float3 onLand)
{
	NightSky s = nightSky();
	behind = aurora(s, ray);
	inFront = s.p.x > 0 && s.r1 > s.r0 ? smoothstep(s.r0, lerp(s.r0, s.r1, 0.25), length(s.cam)) : 0;
	NightSky there = s;
	if (ray.ground > 0) {
		there.cam += ray.dir * ray.ground;
		there.up = normalize(there.cam);
	}
	float groundRadiusM = IniParams.Load(int2(507, 0)).w;
	float altitude = length(s.cam) * s.mPerUnit - (groundRadiusM > 0 ? groundRadiusM : s.rPlanet * s.mPerUnit);
	onLand = auroraSkyLight(there, normal) * (1 - smoothstep(5000, 30000, altitude));
}
