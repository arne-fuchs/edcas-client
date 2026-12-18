// Elite's skybox near a black hole, with the hole's real optics (edcas.ini [ShaderOverrideEdcasBlackHole],
// README.md "Black holes", 2026-11-25). Drawn instead of Elite's skybox aa79b1b7c92b01ac (handling =
// skip, draw = from_caller: Elite's vertex shader, constants and cubemaps), which Elite uses in every
// frame of a system with a black hole (README-ELITE.md, "Black holes").
//
// Elite's own lens is a smooth squeeze of the sky towards the hole with a dark ramp r/R0 in the middle
// (black only at the centre) and its "Einstein ring" on the ramp's edge. Here every pixel's ray is bent
// as a photon in the Schwarzschild metric bends, for a camera at rest at distance r:
//   - the shadow: rays with impact parameter b < (3 sqrt(3) / 2) r_s end in the hole: 0, no light at all;
//   - outside it the ray's direction at infinity (edcas_lens.hlsl: Darwin's exact deflection, checked against
//     an integration of the photon's orbit).
//   The Einstein ring, the second image on the far side and the photon ring at the shadow's edge come out
//   of the mapping; nothing is drawn for them.
// Elite's constants (rows of its cb2): [18].xyz the hole's direction, [21].x = r_s / r (k = 1.000: 0.9991 at
// 950 km, 1.0006 at 5 Mm by the HUD, ed_frame37303 and ed_frame81414), [15], [16], [17] its sky's colour and
// tone. The sky's colour per direction and the tone are Elite's own (`skyColour`, `tone`).
//
// The accretion disc, where the client says there is one (IniParams 551, 552, the blackbody table 560 to 591;
// crates/client/src/black_hole.rs decides from the journal): a thin, opaque Shakura-Sunyaev disc from the
// innermost stable orbit (3 r_s) out to z551, T(R) = T_s (R / r_s)^(-3/4) (1 - sqrt(3 r_s / R))^(1/4). Each pixel's
// photon is followed back along its orbit (Binet's u'' = -u + 3/2 r_s u^2, RK4 in 24 steps a half turn) to where it
// crosses the disc's plane: the first crossing is the near side, the next ones the far side bent over the top and
// under the bottom of the shadow and the disc's ring images. The light there is a blackbody at g T(R), with
//   g = sqrt(1 - 3 r_s / 2R) / (sqrt(1 - r_s / r) (1 - Omega lambda)),
// Omega = sqrt(r_s / 2R^3) c the gas's circular orbit, lambda the photon's angular momentum about the disc's axis
// over its energy: the gravitational redshift, the Doppler shift of the orbiting gas (the approaching side bluer
// and brighter: a blackbody's radiance at g T is the g^3 boost of I_nu) and the camera's blueshift, at rest
// (Luminet 1979). Its brightness is Elite's own: DISC_SUN_SURFACE, the scene's value for a surface as bright
// as the Sun's.
//
// Not modelled: the camera's motion (aberration), the gravitational blueshift of the sky's light at the
// camera (1 / (1 - r_s / r): 1.5 % in frequency at 950 km), the disc's thickness and limb darkening, the
// hole's spin.

cbuffer cb2 : register(b2)
{
	float4 cb2[25];
}
// the sky draw's cb2 of the frame before (edcas.ini ResourceEdcasHoleCbWas; all 0 in the first frame): where the hole was
cbuffer cb2Was : register(b13)
{
	float4 cb2Was[25];
}
// Elite's frame constants as the sky's stars had them the frame before (edcas.ini ResourceEdcasStarCb1; all 0 in the
// first frame): the lit star's place (starPlace, below)
cbuffer cb1Was : register(b12)
{
	float4 cb1Was[127];
}

TextureCube<float4> t0 : register(t0);
TextureCube<float4> t1 : register(t1);
SamplerState s0 : register(s0);
Texture1D<float4> IniParams : register(t120);

#include "edcas_lens.hlsl"

float4 iniRow(int row)
{
	return IniParams.Load(int2(row, 0));
}

// The scene's value of a surface as bright as the Sun's (5778 K), in Elite's units: what the table's 1 is.
static const float DISC_SUN_SURFACE = 0.315;
// The blackbody table (client black_hole.rs): linear sRGB radiance at 10^(3 + i 5/31) K, the Sun's surface 1.
static const int DISC_TABLE = 560;
static const int DISC_TABLE_ROWS = 32;

// A blackbody's linear sRGB radiance at T kelvin, the Sun's surface luminance 1: the table, log-interpolated;
// past 10^8 K Rayleigh-Jeans (radiance as T), under 1000 K the table's first step carried on.
float3 blackbody(float T)
{
	if (T <= 100)
		return 0;
	float l = (log10(T) - 3) * (31.0 / 5);
	if (l >= DISC_TABLE_ROWS - 1)
		return iniRow(DISC_TABLE + DISC_TABLE_ROWS - 1).xyz * (T / 1e8);
	int i = clamp((int)floor(l), 0, DISC_TABLE_ROWS - 2);
	float f = l - i;
	float3 a = log2(max(iniRow(DISC_TABLE + i).xyz, 1e-30)), b = log2(max(iniRow(DISC_TABLE + i + 1).xyz, 1e-30));
	return exp2(lerp(a, b, f));
}

// Elite draws a hot star at some 0.6 of its blackbody's chroma round the same luminance (HIP 63835 A, 84 281 K: blue
// over red 2.08 in the scene target before the tone curve, ed_frame66805, where the blackbody has 3.13). The gas such
// a star lights is cooler than it and only gives its light off again: drawn at its own blackbody colour it stood bluer
// than the star (the disc's 2.95 beside 2.08, round g22). So its colour is the star's as drawn times the gas's
// blackbody over the star's (each channel, the luminance kept): the scattered light the star's colour exactly, the
// heated gas a shade warmer. gTint is that factor, set in main for a disc a hot companion heats (a cool companion's
// disc keeps its released colour: one star measured says nothing of how Elite draws a cool one).
static const float STAR_CHROMA = 0.6;
static float3 gTint = 1;
float3 drawn(float3 c)
{
	float3 d = c * gTint;
	return d * (dot(c, float3(0.2125, 0.7154, 0.0721)) / max(dot(d, float3(0.2125, 0.7154, 0.0721)), 1e-30));
}

// Binet's equation for a photon, u = r_s / r against the angle phi swept: (u, u').
float2 binet(float2 s)
{
	return float2(s.y, -s.x + 1.5 * s.x * s.x);
}

// The thick disc (kind 1; README.md "Black holes", 2026-12-11). IniParams: w560 r_s in metres, w561 the irradiation's
// temperature scale T_i (K at 1 r_s: T_irr = T_i (R / r_s)^(-1/2), Dubus et al. 1999 eq. 20 with C = 5e-4 of
// Mdot c^2), w562 the pressure scale height over the radius at the outer edge (Shakura-Sunyaev's outer zone, Frank,
// King & Raine eq. 5.49: H / R as R^(1/8)), w553 the time in seconds. With w562 = 0 the disc is the flat sheet of
// before (Sagittarius A*'s flow).
//
// The midplane's optical depth (FKR eq. 5.49, Kramers' opacity: 190 alpha^(-4/5) Mdot16^(1/5), 2000 to 6000 for
// alpha = 0.1 and 0.01 to 1 of Eddington; its logarithm is all that is used).
static const float DISC_TAU = 4000;
// The gas's temperature varies as exp(DISC_TURB n), n the turbulence's pattern in -1 to 1 (an assumption: the
// simulations give log-normal fluctuations, Hogg & Reynolds 2016, but no surface brightness figure).
static const float DISC_TURB = 0.15;

// The midplane's optical depth at R (r_s): DISC_TAU out to where the companion's tides cut the disc, then a Gaussian
// fall on the scale height (an edge cannot be sharper than H), 1 at `outer`.
float discTau(float R, float outer, float aspect)
{
	float H = aspect * outer;
	float d = max(R - (outer - sqrt(2 * log(DISC_TAU)) * H), 0) / H;
	return DISC_TAU * exp(-0.5 * d * d);
}

// The photosphere's height over the midplane at R (r_s): where the optical depth from above is 1 in a Gaussian
// column of scale height H = aspect outer (R / outer)^(9/8), z = H sqrt(2 ln tau). 0 where the disc is thin to light.
float discSurface(float R, float outer, float aspect)
{
	if (R < 3 || aspect <= 0)
		return 0;
	float tau = discTau(R, outer, aspect);
	if (tau <= 1)
		return 0;
	return aspect * outer * pow(R / outer, 1.125) * sqrt(2 * log(tau));
}

// The rim is not level: where the stream has met it the gas stands higher. From the X-ray dips and light curves
// of low-mass X-ray binaries the photosphere's angle over the plane runs from some 8 degrees to some 16, one broad
// maximum at orbital phase 0.75 to 0.85, 54 to 90 degrees ahead of the companion, the minimum opposite (4U 1822-37:
// Hellier & Mason 1989, 5 to 12 degrees; Heinz & Nowak 2001, 11 to 18; the mean 12, de Jong et al. 1996). Drawn
// as the mean times 1 + DISC_BULGE cos(azimuth - 72 degrees), the whole disc's thickness with it (the gas keeps
// its height while it goes round: an assumption).
static const float DISC_BULGE = 1.0 / 3.0;
static const float DISC_BULGE_AT = 1.2566;
// The direction in the disc's plane the rim stands highest in (zero: a level rim), set by main.
static float3 gBulge = 0;
// The atmosphere's rim is level (round g19, 2026-12-12; rounds g10 and g14 raised it where the stream lands). The
// thickened rim of low-mass X-ray binaries (Lubow 1989; Armitage & Livio 1996, 1998) stands where the stream's impact
// heats the edge: here the companion's light on that part of the rim (some 5e29 W) outweighs the impact (1/2 Mdot
// v^2, some 3e26 W) a thousand times, so the photosphere keeps its height (H x 1.5 would need T x 2.25), and the gas
// that overflows the rim is the stream's own, some 1 % of the edge's column (tau below 0.3 edge on: the stream drawn
// to the rim, below).

// The tide's outline (2026-12-12, client 0.43.393): the disc reaches the largest periodic orbit round the hole that
// crosses no other (Paczynski 1977; client black_hole.rs `disc_edge`, from scripts/ed-shader/disc_edge.py). It is no
// circle: r / r_max a cubic in c, the cosine of the angle from the companion in the disc's plane, rows w576 to w579
// (the constant first; 0: a round disc). At HIP 63835 0.98 on the companion's side, 1 at 60 degrees, 0.85 on the far
// side. gEdgeDir: the companion's direction in the disc's plane (0: a round disc), gEdgeK the cubic; both set by main.
static float3 gEdgeDir = 0;
static float4 gEdgeK = float4(1, 0, 0, 0);
float edgeShapeC(float c)
{
	return gEdgeK.x + c * (gEdgeK.y + c * (gEdgeK.z + c * gEdgeK.w));
}
float edgeShape(float3 p, float3 n)
{
	if (dot(gEdgeDir, gEdgeDir) < 0.5)
		return 1;
	float3 r = p - n * dot(p, n);
	float l = length(r);
	return edgeShapeC(l > 0 ? dot(r, gEdgeDir) / l : 0);
}

// The photon's height over the photosphere at angle phi of its orbit, u = r_s / r there: nc, ne the disc's axis
// along c and e (z / r = nc cos phi + ne sin phi), bc, be the bulge's direction along them.
float discOver(float u, float phi, float nc, float ne, float bc, float be, float outer, float aspect)
{
	float zr = nc * cos(phi) + ne * sin(phi);
	float r = 1 / u;
	float flat = sqrt(saturate(1 - zr * zr));
	aspect *= 1 + DISC_BULGE * (bc * cos(phi) + be * sin(phi)) / max(flat, 1e-3);
	return abs(zr) * r - discSurface(r * flat, outer, aspect);
}

struct DiscHit
{
	float R;	// the cylindrical radius, r_s
	float g;	// the frequency shift
	float mu;	// the cosine between the ray and the surface's normal
	float alpha;	// how much of what lies behind is hidden
	float az;	// the azimuth about the disc's axis
	float irr;	// the irradiation there over a flared surface's (0 where the surface faces away from the hole)
	float far;	// how far from the camera, r_s
	float3 pos;	// the place from the hole, r_s
	float3 normal;	// the surface's normal there
};

// The photon s = (u, du/dphi) followed in long steps from phi to `to`; false when it leaves for infinity or the hole.
bool discCoast(inout float2 s, inout float phi, float to)
{
	if (to <= phi)
		return true;
	int steps = max((int)ceil((to - phi) / (LENS_PI / 24)), 1);
	float h = (to - phi) / steps;
	[loop] for (int i = 0; i < steps; i++)
	{
		float2 k1 = binet(s), k2 = binet(s + 0.5 * h * k1), k3 = binet(s + 0.5 * h * k2), k4 = binet(s + h * k3);
		s += h / 6 * (k1 + 2 * k2 + 2 * k3 + k4);
		if (s.x <= 0 || s.x >= 1)
			return false;
	}
	phi = to;
	return true;
}

// The photon s = (u, du/dphi) followed in short steps from phi to `to`: 1 and the place where it first goes under the
// photosphere (halved four times onto the surface), 0 when it does not, -1 when it leaves for infinity or the hole.
// way: for a photon far from the hole, which goes straight (u = U cos(phi - delta)), delta and U: the steps are
// then even along its path, t = tan(phi - delta) / U, not in phi. Even in phi they crowd where the photon passes
// the hole, and a ray aimed at the disc's middle stepped over the rim's wall (ed_frame66805, 2026-12-11). U = 0:
// even in phi.
int discMarch(inout float2 s, inout float phi, float to, float2 way, float nc, float ne, float bc, float be, float outer, float aspect)
{
	if (to <= phi)
		return 0;
	if (discOver(s.x, phi, nc, ne, bc, be, outer, aspect) < 0)
		return 1;	// the camera, or the wedge's start, is inside the gas
	const int N = 64;
	float h = (to - phi) / N;
	float ta = way.y > 0 ? tan(clamp(phi - way.x, -1.56, 1.56)) : 0;
	float tb = way.y > 0 ? tan(clamp(to - way.x, -1.56, 1.56)) : 0;
	[loop] for (int i = 0; i < N; i++)
	{
		if (way.y > 0)
			h = (i == N - 1 ? to : way.x + atan(lerp(ta, tb, (i + 1.0) / N))) - phi;
		float2 was = s;
		float2 k1 = binet(s), k2 = binet(s + 0.5 * h * k1), k3 = binet(s + 0.5 * h * k2), k4 = binet(s + h * k3);
		s += h / 6 * (k1 + 2 * k2 + 2 * k3 + k4);
		if (s.x <= 0 || s.x >= 1)
			return -1;
		if (discOver(s.x, phi + h, nc, ne, bc, be, outer, aspect) < 0)
		{
			float g = h;
			[loop] for (int j = 0; j < 4; j++)
			{
				g *= 0.5;
				k1 = binet(was); k2 = binet(was + 0.5 * g * k1); k3 = binet(was + 0.5 * g * k2); k4 = binet(was + g * k3);
				float2 half = was + g / 6 * (k1 + 2 * k2 + 2 * k3 + k4);
				if (discOver(half.x, phi + g, nc, ne, bc, be, outer, aspect) < 0)
					s = half;
				else
				{
					was = half;
					phi += g;
				}
			}
			phi += g;
			return 1;
		}
		phi += h;
	}
	return 0;
}

// Where the photon of a pixel meets the disc, followed back from the camera. v the pixel's direction, H the hole's,
// x = r_s / r, n the disc's axis, outer its edge (r_s), aspect its scale height over the radius there (0: a sheet).
bool discHit(float3 v, float3 H, float x, float3 n, float outer, float aspect, out DiscHit o)
{
	o.R = 0; o.g = 0; o.mu = 1; o.alpha = 1; o.az = 0; o.irr = 0; o.far = 0; o.pos = 0; o.normal = n;
	float ct = dot(v, H);
	float3 e = v - H * ct;
	float st = length(e);
	if (st < 1e-6)
		return false;	// straight at the hole or away from it: along the disc's axis only by chance
	e /= st;
	float3 c = -H;	// from the hole to the camera
	float B = st / (x * sqrt(1 - x));	// impact parameter / r_s
	// the photon's place at phi: c cos(phi) + e sin(phi); it crosses the plane where that is at right angles to n
	float nc = dot(n, c), ne = dot(n, e);
	float bc = dot(gBulge, c), be = dot(gBulge, e);
	float phi1 = atan2(-nc, ne);
	if (phi1 <= 0)
		phi1 += LENS_PI;
	// the photosphere lies within theta of the plane as seen from the hole: the orbit is inside that wedge only
	// within D of a crossing (its tilt to the plane is A)
	float theta = aspect > 0 ? aspect * (1 + DISC_BULGE) * sqrt(2 * log(DISC_TAU)) : 0;
	float A = sqrt(nc * nc + ne * ne);
	float D = theta <= 0 ? 0 : (theta >= A ? LENS_PI : asin(theta / A));
	float2 s = float2(x, sqrt(max(1 / (B * B) - x * x * (1 - x), 0)) * (ct > 0 ? 1 : -1));
	float phi = 0;
	// A photon that stays far from the hole goes straight, u = U cos(phi - delta): it is within 1.15 of the disc's
	// edge, where all the gas is, only from lo to hi. The short steps are spent there, not on the whole wedge
	// (seen from the disc's distance and nearly edge on, the wedge is most of the orbit and the disc a small
	// part of it).
	float lo = 0, hi = 4 * LENS_PI;
	float2 way = 0;
	float U = length(s);
	if (aspect > 0 && U < 0.02)
	{
		float least = 1 / (1.15 * outer);
		if (U <= least)
			return false;
		float delta = atan2(s.y, s.x), w = acos(least / U);
		lo = delta - w;
		hi = delta + w;
		way = float2(delta, U);
	}
	bool hit = false, surface = false, thin = false;
	float2 thinS = s;
	float thinPhi = 0;
	[loop] for (int k = 0; k < 3 && !hit && !thin; k++)
	{
		float to = phi1 + k * LENS_PI;
		if (!discCoast(s, phi, clamp(max(to - D, lo), phi, to)))
			return false;	// gone off to infinity, or into the hole, before the disc
		if (D > 0)
		{
			// in the wedge: short steps, and the first one that ends under the photosphere holds the surface
			int m = discMarch(s, phi, clamp(min(to, hi), phi, to), way, nc, ne, bc, be, outer, aspect);
			if (m < 0)
				return false;
			hit = surface = m > 0;
		}
		if (!hit)
		{
			if (!discCoast(s, phi, to))
				return false;
			float R = 1 / s.x;
			if (aspect <= 0)
				hit = R >= 3 && R <= outer;
			else if (R >= 3)
			{
				// beyond the photosphere's rim the gas is thin: it hides part of what lies behind, unless the
				// photon meets the photosphere's other half right after (below)
				float tau = discTau(R, outer, aspect);
				float3 t = (e * cos(phi) - c * sin(phi)) - (c * cos(phi) + e * sin(phi)) * (s.y / s.x);
				float mu = max(abs(dot(normalize(t), n)), 0.05);
				if (tau > 0.01)
				{
					thin = true;
					thinS = s;
					thinPhi = phi;
					o.alpha = 1 - exp(-tau / mu);
				}
			}
		}
		if (!hit && D > 0)
		{
			// past the plane the photon is still in the wedge: a ray that crossed the plane outside the rim meets
			// the rim's other half from there
			int m = 0;
			if (discCoast(s, phi, clamp(lo, phi, to + D)))
				m = discMarch(s, phi, clamp(min(to + D, hi), phi, to + D), way, nc, ne, bc, be, outer, aspect);
			else
				m = -1;
			if (m < 0 && !thin)
				return false;
			hit = surface = m > 0;
		}
	}
	if (!hit && thin)
	{
		hit = true;
		s = thinS;
		phi = thinPhi;
	}
	else if (hit)
		o.alpha = 1;
	if (!hit)
		return false;
	float r = 1 / s.x;
	float3 P = (c * cos(phi) + e * sin(phi)) * r;
	float z = dot(P, n);
	float3 radial = P - z * n;
	float R = length(radial);
	if (R < 3)
		return false;
	radial /= R;
	o.R = R;
	o.far = length(P - c / x);
	o.pos = P;
	o.normal = dot(c, n) < 0 ? -n : n;
	float3 a1 = normalize(cross(n, abs(n.y) < 0.9 ? float3(0, 1, 0) : float3(1, 0, 0)));
	o.az = atan2(dot(radial, cross(n, a1)), dot(radial, a1));
	if (surface)
	{
		aspect *= 1 + DISC_BULGE * dot(radial, gBulge);
		float zs = discSurface(R, outer, aspect);
		float slope = (discSurface(R * 1.01, outer, aspect) - zs) / (0.01 * R);
		float3 normal = normalize((z < 0 ? -n : n) - slope * radial);
		o.normal = normal;
		float3 t = (e * cos(phi) - c * sin(phi)) - (c * cos(phi) + e * sin(phi)) * (s.y / s.x);
		o.mu = abs(dot(normalize(t), normal));
		// the hole's light meets a flared surface at the angle (z / R)(d ln z / d ln R - 1), 1/8 of z / R: what
		// the irradiation's constant stands for. The rim, which turns away from the hole, gets none.
		o.irr = clamp(dot(normal, -P / r) / max(0.125 * zs / R, 1e-6), 0, 4);
	}
	// lambda: the photon's angular momentum about n over its energy, b times the cosine; the photon runs
	// the other way from the traced ray, whose orbit turns about c x e.
	float lambda = -B * dot(cross(c, e), n);
	float omega = sqrt(0.5 / (R * R * R));
	o.g = sqrt(1 - 1.5 / R) / (sqrt(1 - x) * (1 - omega * lambda));
	return true;
}

float discHash(float2 p)
{
	return frac(sin(dot(p, float2(127.1, 311.7))) * 43758.5453);
}

// Smooth noise in -1 to 1, of period m in y.
float discNoise(float2 p, float m)
{
	float2 i = floor(p), f = p - i;
	f = f * f * (3 - 2 * f);
	float y0 = i.y - m * floor(i.y / m), y1 = y0 + 1 >= m ? 0 : y0 + 1;
	return lerp(lerp(discHash(float2(i.x, y0)), discHash(float2(i.x + 1, y0)), f.x), lerp(discHash(float2(i.x, y1)), discHash(float2(i.x + 1, y1)), f.x), f.y) * 2 - 1;
}

// The turbulence's pattern at R (r_s) and azimuth az, -1 to 1: eddies of a few scale heights that turn with the gas
// (omega, rad/s, anticlockwise about the axis), are sheared into trailing arcs by the faster gas inside them and
// live half a turn to one (the turbulence's own time is 1 / omega, a sixth of a turn). Each radius takes its
// pattern from the two layers whose lifetimes (20 s times a power of 2) lie round half its orbit; a layer's pattern is born unsheared twice in its lifetime and fades in and out.
float discTurbulence(float R, float az, float omega, float time)
{
	const float P0 = 20;
	float jf = log2(max(0.5 * 6.2831853 / omega / P0, 1));
	float j0 = floor(jf), w = jf - j0;
	float lr = log(R);
	float sum = 0;
	[unroll] for (int a = 0; a < 2; a++)
	{
		float j = j0 + a;
		float P = P0 * exp2(j);
		float turn = 6.2831853 / P;	// the layer's own rate: only the difference to it shears
		[unroll] for (int i = 0; i < 2; i++)
		{
			float age = frac(time / P + 0.5 * i + 0.37 * j) * P;
			float psi = az - frac(time * turn / 6.2831853) * 6.2831853 - (omega - turn) * age;
			float2 q = float2(lr * 2.6 + 17 * j + 5 * i, psi * (16 / 6.2831853));
			float n = 0.7 * discNoise(q, 16) + 0.3 * discNoise(q * 4 + 31, 64);
			sum += (a == 0 ? 1 - w : w) * (1 - abs(2 * age / P - 1)) * n;
		}
	}
	// faster than the picture can follow (an orbit under 2 s): smooth
	return sum * saturate(6.2831853 / omega / 2 - 0.5);
}

// The picture look (the owner, 2026-12-11: "More like it is shown in pictures"). The disc drawn to its physics at
// HIP 63835 B is a white lozenge: seen edge on from where one arrives, heated to one blue-white by a companion 170
// times brighter than it, and on the brightness Elite gives its stars 4000 K and 80 000 K are both near white.
// The owner chose the look of the well-known pictures over that: a thin sheet of streaked gas in warm colours.
// What stays physics: where the disc is and how it lies (the orbit's plane), its size, the light's path round
// the hole (the far side arching over the shadow, the ring), the Doppler shift and beaming of the orbiting gas,
// the gas turning at its orbital speed. What is the look: the colours (a temperature for the eye, DISC_SHOW_T at
// the rim rising inwards as R^-DISC_SHOW_FALL to at most 6200 K, where the gas's own runs from 4400 K to
// millions), the brightness (DISC_SHOW_RIM at the rim, as R^-0.6 inwards to 12 times), the streaks' and the broad rings'
// contrast and the see-through outer part.
// Off since 0.43.393 (the owner, 2026-12-11, with a photo of the released disc at HIP 34707 B: "It was way more
// 'minimal' ... This was the old look", "not perfect but it was going into a better direction"): the fed disc is
// the released one again, a thin smooth sheet in its blackbody colours, and what is added to it is only what was
// missing in its physics (the companion's heating, below). The picture look stays in the file, switched off.
static const bool DISC_PICTURE = false;
// Elite dims a star's surface as it shrinks in view (round g7, 2026-12-12, measured on HIP 63835 A's scene values
// before the tonemap: 1.65 at 26 degrees' angular radius, ed_frame27283; 1.27 at 8.4, ed_frame41133; 0.095 at
// 1.9, ed_frame49793): its full brightness 0.437 (T/6228)^0.48 times a^p / (a^p + a0^p), a the angular radius in
// degrees, fitted p 2.73, a0 5.4. The disc never stands brighter than its true ratio to the star as drawn (its
// radiance over the star's, some 0.4 at HIP 63835 B): at 1000 ls it was three times brighter than the star.
static const float STAR_DIM_P = 2.73;
static const float STAR_DIM_A0 = 5.4;
// The sheet thins out at its rim, where the companion's tide cuts the disc off: its optical depth straight through,
// DISC_RIM rimTaper(e) with e = (1 - u) / DISC_RIM_WIDTH (at most 1) and u the radius over the outer one, is thick but for the
// outer few per cent, which fade into the sky (round g3, 2026-12-12: a fade over the outer half read as out of focus).
// 3 (round g26, 2026-12-12, the owner's order: Elite's look first, realism third): the sheet thins out over its outer
// half (DISC_RIM_WIDTH), as Elite's rings thin out into space. 30 before (electron scattering through an alpha disc
// at a tenth of Eddington, Sigma ~ 90 g/cm^2, round g6): opaque to its last few per cent, its edge read as cut ("a
// hard, evenly filled plate").
static const float DISC_RIM = 3;
// The fade's width over the outer radius. The tide cuts the disc off within a few scale heights of its edge, and a
// steady disc keeps its column (Sigma ~ R^-1, tau ~ 40) to there: opaque to some 0.9 of the radius, closing over the
// last tenth (round g15, 2026-12-12: 0.3). Round g29c (the look first): over the outer half, the disc's light falling
// with it (discLook); closing over the last 0.3 its edge read as a moon's limb.
static const float DISC_RIM_WIDTH = 0.5;
// The taper (round g7b): e^2 (3 - 2e), which meets the full column with no kink (e^2 alone broke its slope at
// e = 1: a faint ring at 0.65 of the radius) and goes as 3e^2 at the rim (the same fade there as e^2 over 0.35).
float rimTaper(float e)
{
	return e * e * (3 - 2 * e);
}
// The fringe (round g28, 2026-12-12, the Elite rater of g26: "a faint fringe reaching about 0.2-0.3 R past the
// outline"; the blind viewer: "no glow of its own"): the gas the tide strips off the rim thins out past the outline
// instead of ending at it, its optical depth straight through DISC_FRINGE_TAU there and falling e-fold over each
// DISC_FRINGE_W of the radius further out. Face on a faint glow round the disc that follows its outline in every
// view; edge on the band's ends run out into points. Integrated out to DISC_FRINGE_OUT outer radii.
static const float DISC_FRINGE_TAU = 0.25;
static const float DISC_FRINGE_W = 0.1;
static const float DISC_FRINGE_OUT = 1.4;
// The optical depth straight through over DISC_RIM at u, the radius over the outline's: the rim's taper and the fringe.
float rimColumn(float u)
{
	return rimTaper(saturate((1 - u) / DISC_RIM_WIDTH)) + DISC_FRINGE_TAU / DISC_RIM * exp(-max(u - 1, 0) / DISC_FRINGE_W);
}
// The stream ends at the rim, where it runs into the disc's gas (round g13, 2026-12-12: carried on inside to 0.88 of
// the radius, its tail showed through the rim's soft edge, edge on a bright line along the plane out of the band).
static const float DISC_STREAM_END = 1.0;
// The look's exposure (round g26, 2026-12-12, the owner's order: Elite's look first; 0.5 then, 0.3 since round g29c):
// the disc, its stream and its corona at this part of the star's own exposure (face, in main). At the star's own the
// star-lit face sat on the tone curve's shoulder (8-bit 233 to 249), a second white body beside the star ("a near-white
// egg" from 206 ls), and its star-side brightening was lost in the shoulder; Elite keeps lit gas and dust in the
// mid-tones and only stars clip.
static const float DISC_LOOK_EXPOSURE = 0.3;
// The look's falloff (round g27, 2026-12-12, the Elite and looks raters of g26): the disc brightest in its middle and
// down to DISC_LOOK_RIM of that at the rim (discLook), so it reads as glowing gas thinning outwards and its ends taper
// edge on. Not the physics: the star heats the whole face about alike (its gas's own heat and the X-rays matter only
// in the middle tenth).
static const float DISC_LOOK_RIM = 0.3;
// The middle, heated by the inner disc's X-rays: some 25 times the face's brightness in a point of a few pixels ("a
// specular glint"), held to at most DISC_LOOK_CORE times the face's temperature, a soft core about a tenth of the
// radius wide (round g27).
static const float DISC_LOOK_CORE = 0.22;
// Edge on, the band at DISC_LOOK_H of its height (round g29, the Elite rater of g27b: "a crisp line 2 to 6 px thick,
// with haze fading off it", as Elite draws a ring in its own plane; the gas's scale height H/R from the client, w562,
// drew a 45 px tube at 35 ls). The stream's height at the rim goes with it.
static const float DISC_LOOK_H = 0.35;
float discAspect()
{
	return iniRow(562).w * DISC_LOOK_H;
}
// The stream's width over the client's (w570), from its root to the rim (round g29b, both raters: "a searchlight
// cone", 120 px wide at the star and 23 at the rim): narrow where it leaves the star, where it is opaque and so looks
// wider, and wider where it thins out, so that it shows about one width all along, about the band's height edge on.
// Round, but no higher than three of the rim's scale heights, about the band's height edge on (round g29: flat as the
// rim all along, seen along the plane it was a hard opaque line).
// Rounds d2 to d4 (2026-12-13): 0.85 of 0.2 and 0.38 (0.45 widened +33-50 % downstream, "back toward the searchlight
// bar"; the light's power, STREAM_GAMMA, widened it more: "a heavier hose").
static const float STREAM_LOOK_ROOT = 0.17;
static const float STREAM_LOOK_END = 0.323;
float discLook(float u)
{
	// round g29c (both raters of g27b: "a slow fall ending in a cliff reads as a lit sphere's limb"): falling
	// steadily from near the middle, no plateau
	return lerp(1, DISC_LOOK_RIM, smoothstep(0.15, 0.9, u));
}
// Where the look is taken (round g29c): the point in the disc's plane that the pixel's straight ray passes, as if the
// sheet stood at least DISC_LOOK_FLOOR open to the view (|cos| of the axis to the ray). Seen more open than that it is
// where the ray crosses the plane, the radius of the gas seen face on; nearer edge on the band's height maps to a
// radius, so the band is brightest along its middle and fades up and down and to its ends. (The seen gas's own radius
// drew a bright seam along the band edge on, round g29: rays that clear the near rim reach the middle.)
static const float DISC_LOOK_FLOOR = 0.03;
float3 lookPoint(float3 O, float3 v, float3 axis)
{
	float3 pc = O - v * dot(O, v);	// the ray's closest point to the hole: all its points' place on the sky
	float3 m = cross(v, axis);
	float sm = length(m);
	if (sm < 1e-4)
		return pc;	// face on: in the plane already
	m /= sm;	// the sky's direction along the plane
	float3 w = cross(axis, m);	// in the plane, across it
	float3 sk = cross(m, v);	// the sky's direction across the plane
	float ws = dot(w, sk);	// minus the cosine of the axis to the ray: how w shows on the sky
	return dot(pc, m) * m + w * (dot(pc, sk) / (ws < 0 ? -max(-ws, DISC_LOOK_FLOOR) : max(ws, DISC_LOOK_FLOOR)));
}
static const float DISC_SHOW_T = 2500;
static const float DISC_SHOW_FALL = 0.22;
static const float DISC_SHOW_RIM = 0.07;	// the rim's brightness on the scene's scale

// The picture's scale. The well-known pictures show a disc some 20 r_s wide, where the hole's shadow is a quarter
// of the disc and the far side's light arches over it. A real disc round a hole of a star's mass is thousands of
// times wider (HIP 63835 B's 75 900 r_s): its shadow is a point. For the look the disc's light is traced round a
// hole that is DISC_SHOW_OUTER r_s' to the disc's edge: the shadow, the arch, the ring and the Doppler brightening
// of the side that comes towards one are a 20 r_s disc's, drawn at the real disc's size. The sky's own lens
// stays the real hole's.
static const float DISC_SHOW_OUTER = 20;
// one turn of the gas at the inner edge, seconds (the real gas at that place takes half an hour)
static const float DISC_SHOW_TURN = 90;

// The streaks, 0 to 1: gas drawn out along its orbit. Three sizes of noise, each some 14 times longer round the
// hole than across, wound into trailing arcs by the faster gas inside; a layer lives DISC_STREAK_LIFE turns, is
// born unwound twice in that and fades in and out. foot: the pixel's size in ln R, to leave out what is finer.
static const float DISC_STREAK_LIFE = 0.5;
float discStreaks(float R, float az, float omega, float time, float foot)
{
	float P = DISC_STREAK_LIFE * 6.2831853 / omega;
	float lr = log(R);
	float sum = 0, weight = 0;
	[unroll] for (int i = 0; i < 2; i++)
	{
		float age = frac(time / P + 0.5 * i) * P;
		float cycle = floor(time / P + 0.5 * i);
		float psi = az - omega * age;	// the gas's own azimuth when the layer was born
		// omega falls with R: P is per radius, so a layer's birth is not at one time everywhere; quantised in
		// ln R (bands 0.35 wide) it would tear. So the winding is taken as the shear within a band only.
		float wind = 1.5 * omega * age;	// d psi / d ln R
		float2 q = float2(lr * 9 + 13.7 * i + 7.3 * frac(cycle * 0.618), psi * (8 / 6.2831853));
		float fine = saturate(1.5 - 2 * (9 + wind * (8 / 6.2831853)) * foot);
		float n = 0.42 * discNoise(q, 8)
			+ 0.33 * discNoise(float2(q.x * 3.1 + 5, q.y * 2), 16) * fine
			+ 0.25 * discNoise(float2(q.x * 9.7 + 11, q.y * 4), 32) * fine * saturate(1.5 - 6 * (9 + wind) * foot);
		float k = 1 - abs(2 * age / P - 1);
		sum += k * n;
		weight += k * k;
	}
	return saturate(0.5 + 0.9 * sum / sqrt(max(weight, 1e-3)));
}

// Elite's sky colour in a direction (its two cubemaps' product), before its exposure and tone.
float3 skyCube(float3 d)
{
	return t1.Sample(s0, d).xyz * float3(3.24044061, 1.64095843, 12.195122) * t0.Sample(s0, d).x * 3;
}

// The same with the look's footprint given (gx, gy: how d changes across the pixel).
float3 skyCubeGrad(float3 d, float3 gx, float3 gy)
{
	return t1.SampleGrad(s0, d, gx, gy).xyz * float3(3.24044061, 1.64095843, 12.195122) * t0.SampleGrad(s0, d, gx, gy).x * 3;
}

// Elite's tone of the sky (its skybox's branch on cb2[17].x, unchanged): c the cubemap colour of the
// pixel's image, col the colour so far, w = TEXCOORD3.x.
float3 tone(float3 c, float3 col, float w)
{
	if (asuint(cb2[17].x) == 0)
		return col;
	const float3 lum = float3(0.2125, 0.7154, 0.0721);
	float w0 = cb2[17].y + 1;
	float a = saturate(w * 0.0833333358);
	float hi = asuint(cb2[16].w) != 0 ? a * 8 - 7 : cb2[17].z;
	float ex = w <= 12 ? a * -0.875 + 1 : saturate((w - 12) * 0.166666672) * -0.09375 + 0.125;
	ex = asuint(cb2[16].w) != 0 ? ex : cb2[17].w;
	float L = exp2(log2(dot(exp2(log2(c) * 0.15), lum)) * ex);
	w0 = L * (hi - w0) + w0;
	float Y = max(dot(col, lum), 9.999999939e-09);
	w0 += log2(Y * 8);
	float3 o = ((Y - col) * 0.15 + col) * float3(0.7, 0.855, 0.855);
	return exp2(w0 - 3) * o / Y;
}

float erfApprox(float x)	// Winitzki's approximation, within 2e-3
{
	float x2 = x * x;
	return sign(x) * sqrt(1 - exp(-x2 * (1.2732395 + 0.147 * x2) / (1 + 0.147 * x2)));
}

// The stream's own light (round g20, 2026-12-12): its gas, ionised by the companion, emits free-free light as well as
// scattering the star's. Free-free absorption (Rybicki & Lightman eq. 5.18b): 3.692e8 (1 - e^(-h nu / kT)) T^(-1/2)
// nu^-3 n_e sum(Z^2 n_i) g_ff per cm, with helium (Y = 0.27: sum(Z^2 n_i) = 1.156 n_e) and g_ff = 1.3 (h nu / kT ~ 0.5,
// gamma^2 ~ 3). It goes as the density squared: along a ray through the Gaussian cross-section tau_ff / tau_es =
// a n_c exp(-q / 2) / (sqrt(2) sigma_T), with the middle's density n_c = tau_face / (sigma_T sqrt(2 pi) sigma_z), so
// tau_ff / tau_es = STREAM_FF lambda^3 T^(-1/2) (1 - e^(-hc / lambda kT)) tau_face exp(-q / 2) / sigma_z, lambda in um
// (STREAM_LAMBDA: the three colours), sigma_z in m, STREAM_FF = 3.692e8 1.5 / (2 sqrt(pi) sigma_T^2 c^3) in those units.
// The gas's temperature is a grey gas's in the star's diluted light, T = W^(1/4) T* (at HIP 63835 67 kK by L1, 54 kK
// at the rim; free-free alone gives some 20 % less near L1); the thin gas's light hardly depends on it (it goes as
// T^(-1/2) e^(-h nu / kT)). At HIP 63835 tau_ff is 0.74 tau_es by L1 and 0.17 at the rim, where the stream is focused
// into the rim's height: the stream 1.4 times as bright by L1, 1.6 times midway and at its end (1.5 and 1.8 times
// with its free-bound light, below).
static const float STREAM_FF = 1.3127e11;
static const float3 STREAM_LAMBDA = float3(0.61, 0.55, 0.465);

// ... and its free-bound light (round g25): electrons recombining into hydrogen's third and higher levels and into
// ionised helium's fifth and higher emit in the visible with the free-free light's shape (e^(-h nu / kT)), so the two
// keep one ratio there. Per ion j_fb / j_ff = 2 x sum(e^(x / n^2) / n^3) over the levels whose edge lies under h nu,
// x = Z^2 13.6 eV / kT (the hydrogenic bound-free over free-free opacity, as in Gray's book, g_bf 1), hydrogen 0.73
// and helium 0.27 of sum(Z^2 n_i) (Y = 0.27), over STREAM_FF's g_ff 1.3: 0.32 to 0.37 of the free-free light at
// 67 kK, 0.41 to 0.48 at 54 kK (red the least: helium's fifth edge, 2.18 eV, lies between red and green).
float3 freeBound(float T)
{
	float x = 157800 / max(T, 1000);
	float3 r = 0;
	[loop]
	for (int n = 3; n <= 12; n++)
	{
		float nn = n * n;
		float he = 0.27 * 8 * x * exp(4 * x / nn) / (nn * n);
		r += 0.73 * 2 * x * exp(x / nn) / (nn * n) + he * float3(n >= 6 ? 1 : 0, n >= 5 ? 1 : 0, n >= 5 ? 1 : 0);
	}
	// the levels past the twelfth: the sum of 1 / n^3 from 13 on, 1 / (2 12.5^2)
	r += (0.73 * 2 * x * exp(x / 156.25) + 0.27 * 8 * x * exp(4 * x / 156.25)) / 312.5;
	return r / 1.3;
}
// The stream is drawn as a sum of its straight pieces (round g21, 2026-12-12; the nearest piece alone, with a path
// factor that jumped where the nearest piece changed, drew faint arcs across the stream's root): each piece an endless
// tube whose gas is weighted along its length by an erf window that meets the next piece's over STREAM_BLEND widths
// (the windows sum to 1 along the stream), so the column it adds is exact: along the ray the endless tube's column is
// a Gaussian round the densest point, and seen along the piece that Gaussian spread through the window is an erf.
static const float STREAM_BLEND = 0.5;
// Electrons scatter light as (3/4) (1 + cos^2 Theta) (Thomson; round g22, 2026-12-12: isotropic before), Theta between
// the star's light and the ray to the camera. Averaged over the star's disc (uniformly bright, half-angle a; along its
// centre's direction <cos^2> = (1 + cos a + cos^2 a) / 3, across it half the rest): seen side on 0.75 of the isotropic
// light, along the star's line up to 1.5, and near the star's surface, where the star fills half the sky, isotropic.
float thomson(float c0, float ca)
{
	float m = (1 + ca + ca * ca) / 3;
	return 0.75 * (1 + c0 * c0 * m + (1 - c0 * c0) * (1 - m) / 2);
}

// The disc as a picture on the sky (2026-12-12, client 0.43.396; the owner after rounds g26 to g32c: "we need to work
// again with the skybox and not trying to physically build something in the game"). With DISC_SKY the sky's shader
// paints a glow where the disc stands on the sky (skyPoint, skyCorona, below): its place, tilt, size and oval outline
// from the client's rows, its colour the star's as Elite draws it; light only: no thickness, no lighting, no depth among
// Elite's bodies (it stays behind them, as the sky does). The lens bends the sky behind it, not the glow. The stream is
// drawn by its gas column as light only (streamHit). Without DISC_SKY: the physical disc of 0.43.386 to 0.43.395 (a
// sheet with an atmosphere, its rim's wall and corona, put among Elite's bodies). The look was chosen by blind side by
// side rankings of looks built from scratch (scripts/ed-shader/README.md, rounds s1 to s6).
static const bool DISC_SKY = true;
static const float SKY_EXPOSURE = 0.3;	// the face's level, as DISC_LOOK_EXPOSURE (of its true ratio to the star)
static const float SKY_FLOOR = 0.02;	// the thinnest the disc's ellipse gets edge on, of its length (round s2: a line)
static const float SKY_SLANT = 0.2;	// a glowing sheet seen slanted is brighter: (1 / open)^SKY_SLANT (s2: 0.4 was a bar)
// The gas layer (2026-12-13, the owner flying through HIP 63835 B's disc on 0.43.403: "the disk is super slim. Moving
// through it, makes the disk suddenly "teleport" it to the other side", ed_frame46384 and ed_frame48324). Within the
// disc's radius and close to its plane the sheet's face fills the half of the sky towards the plane, and crossing the
// plane swapped that half in one frame. The gas has a height: within SKY_LAYER times SKY_FLOOR of the camera's distance
// from the axis (H/R 0.02, as thin as the disc shows edge on) the half of the sky away from the plane shows the gas
// above as the gas below (the ray mirrored in the plane), fading out towards the layer's surface. In the middle the
// whole sky glows, and on both sides of the plane the two halves are the same picture. Only within the disc's radius
// (from 0.85 of it): beyond its rim the disc is a line edge on as before. The gas would hide the hole from within (its
// near side hides half the shadow already from just above the plane); the hole stays visible (the owner, 2026-12-12:
// "Player will definitely miss it"): in the layer's middle both halves lay SKY_LAYER_HOLE of their light over the
// shadow, the half towards the plane all of it again at the layer's surface (replay ed_frame46384, layer.py: with all of
// it the shadow was gone within half the layer, two pale crescents of the ring left).
static const float SKY_LAYER = 1;
static const float SKY_LAYER_HOLE = 0.4;
// Deep in the disc (nearer the hole than 3.5 SKY_NEAR of its radius, full from SKY_NEAR) the glow's brightest part fills half
// the sky from edge to edge: a white wall up to a hard horizon (2026-12-17, replays of the owner's view 1.95 ls from
// GRS 1915+105). There the gas thins out to SKY_NEAR_LIGHT of its light, the sky showing through, and to
// SKY_NEAR_HOLE of that before the hole's shadow; and its horizon is soft by the gas's own thickness, some
// SKY_NEAR_RIM radians (w562, 0.04 there), up to SKY_NEAR_HIGH of the radius above the plane.
static const float SKY_NEAR = 0.2;
static const float SKY_NEAR_LIGHT = 0.08;
static const float SKY_NEAR_HOLE = 0.08;
static const float SKY_BAND_HOLE = 0.6;	// the inner gas's band keeps this much of its light where it crosses the shadow
static const float SKY_NEAR_RING = 0.25;	// the ring of light round the shadow keeps more of its light
static const float SKY_NEAR_RIM = 0.05;
static const float SKY_NEAR_HIGH = 0.1;
static const float SKY_STREAM_CAP = 0.6;	// the stream's light eases off past this (no flat top: not a rod)
static const float SKY_STREAM_END = 0.6;	// the stream runs on into the disc to this share of its radius ...
static const float SKY_STREAM_FADE = 0.9;	// ... fading out from this share of its length (s2: no cap at the rim; s4: into visible glow;
	// d1: from 0.75 it "never arrives")
static const float SKY_FAR_DEG = 3;	// far off, the disc's exposure as if the star stood at least this wide (degrees)
// The hole on the glow (the owner on 0.43.396: "the black hole itself is not visible anymore ... Player will
// definitely miss it"). At its true size its shadow is a point beside a disc some 60 000 r_s wide; the picture draws
// it as a hole SKY_HOLE_OUTER of its own r_s inside the disc's edge (the released look's scale, DISC_SHOW_OUTER): its
// shadow 0.13 of the disc's radius, the gas's inner edge (3 of its r_s) at 0.15: the shadow, a soft ring of light
// round it, the near side over it where the disc is seen slanted. Chosen by blind rankings (rounds h1 to h6,
// scripts/ed-shader/README.md) over the disc's light traced round the picture's hole (the released look's shadow and
// arch: "a black pit", "a cauldron") and the sky bent round it (Elite's dark lens: "a hard black coin", gone edge on).
// false: no hole (0.43.396).
static const bool SKY_HOLE = true;
static const float SKY_HOLE_OUTER = 20;
static const float SKY_HOLE_IN = 3 / SKY_HOLE_OUTER;	// the gas's inner edge, of the disc's radius
// That share was chosen at HIP 63835, where the disc ends at 75 900 r_s: the hole stands there at 3800 times its true
// size. It is the hole's own size that counts: at GRS 1915+105 the disc is 1.16 million r_s wide, and a hole of its
// share was 58 000 times too large, a shadow 21 ls in radius with the ship arriving at the hole (2026-12-17,
// ed_frame112147 and ed_frame125293, the owner: "the black hole is gigantic"). So SKY_HOLE_SCALE holds for every hole,
// whatever its disc (a narrower disc keeps the share). A hole of one size still filled
// 73 degrees of the view 1.95 ls from this one, where Elite's own is 12 degrees wide (the owner's two screenshots from one
// place, "From a distance it looks right but up close it is weird"). Elite's stands at one size on the sky from almost
// everywhere. So ours grows as one nears it up to SKY_HOLE_MAX radians, Elite's size, and on again only where the true
// shadow is larger, within some 25 r_s. (Growing on with the reach of Elite's lens, 0.43.441, it filled the view 332 km
// from this hole, 8 r_s: ed_frame44074 and ed_frame46355; the true shadow is 35 degrees wide there.)
static const float SKY_HOLE_MAX = 0.105;
static const float SKY_HOLE_SCALE = 3800;
static const float SHADOW_LS = 0.5;	// the least depth the shadow is written at, light seconds (main, holeLs)
static const float SKY_SWIRL_TURN = 90;	// the gas's clock: seconds a turn takes at that edge (26 minutes at the rim; skySwirl,
	// below; the stream's lumps run on it too)
static const float SKY_RING = 2.0;	// the ring's light, of the glow's at the inner edge (h1a's 1.5 added: 2.5 to 3.5x; h1b 1.3: gone)
static const float SKY_RING_SIDE = 0.6;	// edge on the ring this bright at its sides, full above and below the hole: the far side's
	// light bent over and under it (round h13: "the only candidate where you see light bent over and under the hole")
static const float SKY_RING_W = 0.25;	// its fade outwards from a crisp inner edge, e-fold of the shadow's radius (>= 3 px)
static const float SKY_HOLE_FEATHER = 0.15;	// the near side's edge over the shadow, of the shadow's radius on the sky
static const float SKY_LENS_DARK = 0.08;	// Elite's dark lens: this much darker just outside the ring (what lies behind the hole:
	// the near side's gas before it stays, round h12: darkened outside the shadow only, its edge showed through the
	// glow as "a circle at 1.3 R", "a glass marble")
static const float SKY_HOLE_SOFT = 0.35;	// the shadow's edge a ramp this wide, of its radius, at least 1.4 px (h11: crisp, "a black
	// marble", "a total eclipse"; h12: 0.22, "a dark lens in a soft ring"; h16: 0.35, "closer to Elite's soft dark lens")
// Light bent round the picture's hole (the owner on 0.43.397: "where is the light bending? Does it not warp the light
// around it?"): round the true hole all of it lies inside the picture's shadow (just outside it a star moves 0.015
// degrees). SKY_BEND_SKY bends the sky round the picture's hole, as Elite's own black holes do: chosen blind (round h7)
// over the disc's own light bent round it ("a glass dome over a bowl", "an eyeball in a socket") and both.
static const bool SKY_BEND_SKY = true;
static const float SKY_BEND_NEAR = 3;	// bent as round the picture's hole out to this many of its shadow's radii,
static const float SKY_BEND_FAR = 8;	// easing to the true hole's bending by this many (h7: 3 to 6, close in a hairline;
	// bent all the way out, the pass's drawn area ended in a blocky edge at 1000 ls)
static const float SKY_BEND_RIM = 1.25;	// the sky's light fading in from the shadow's edge to this many of its radii (no
	// bright line on the shadow, round h7; h9: 1.35 with more blur, "a timid answer")
static const float SKY_BEND_PX_LO = 8;	// none of it where the shadow's radius is under this many pixels, all of it from
static const float SKY_BEND_PX_HI = 13;	// this many (h8: at 206 and 1000 ls "a speckled blot", "a warm smear")
static const float SKY_BEND_SMEAR = 0.5;	// the bent sky averaged over five looks this many pixels apart along the ring
	// round the hole (h10: the arcs "a chain of 2-3 px blobs"; a lens smears stars into streaks)
static const float SKY_BEND_BLUR = 1.5;	// the bent sky looked up this much wider than its footprint (h8: arcs "beaded"; h9: 2.5, "a timid answer")

// The stream polished (2026-12-13, the owner: "Can you polish the back hole's drain from the star?"; blind rounds d1 to
// d4, ed-captures/blackhole/loop-log.md). The raters on 0.43.400's stream (4 to 4.5 of 10): a clipped bar at the star
// ("a lightsaber", the hole "skewered on a rod"), faded out before it reached the disc, still while the disc turned.
// With DISC_SKY now:
// - its light compressed by a power about STREAM_PIVOT instead of by SKY_STREAM_CAP alone: the root some half as
//   bright and still round on top (a Gaussian stays a Gaussian; round d1: the cap at 0.3 flattened it);
// - its end's gas STREAM_LIFT times denser from 0.4 to 0.8 of its length, no higher than the disc's edge-on line
//   (STREAM_TAPER) and faded only in its last tenth (SKY_STREAM_FADE): it reaches the disc;
// - lumps carried along it on the disc's clock (streamLumps), its width swelling with them (STREAM_WOBBLE);
// - where it lands a glow trailing downstream round the rim (STREAM_LAND), the lumps carried on through it: "the
//   stream reaches the disc at full strength and swings into the rim as one soft hook, like Elite's galaxy band
//   dragged into arcs round its hole". In this disc, heated by the hole's X-rays, the true impact spot would not show
//   (half the stream's energy of motion, 6e26 W, against 2e31 W): the glow is the look's.
// The rounds: one noise scale drew "a regular row of links", lumps shorter than the stream is wide stripes, width
// swinging +-40 % "sausage links" and "cotton balls"; a glow without the lumps "a splash, not a turn".
static const float STREAM_GAMMA = 0.6;	// the light to this power about STREAM_PIVOT (of the gas's xs, the sky's stream light)
static const float STREAM_PIVOT = 0.1;
static const float STREAM_LIFT = 1.6;
static const float STREAM_TAPER = 1;	// the end's height, of the disc's edge-on half thickness (SKY_FLOOR of its radius)
static const float STREAM_FLOW = 0.3;	// the lumps: the gas's depth times exp(this n), n about -1 to 1
static const float STREAM_FLOW_LUMP = 4.12;	// a lump's length at the stream's end, in its widths there (stretched less towards the star)
static const float STREAM_FLOW_ROOT = 0.3;	// the gas's speed at the star, of its speed at the end
static const float STREAM_FLOW_FAST = 1.2;	// its speed at the end, of the disc's gas there (SKY_SWIRL_TURN)
static const float STREAM_WOBBLE = 0.3;	// its width times 1 + this n
static const float STREAM_LAND = 0.4;	// the landing glow, of the disc's light there
static const float STREAM_LAND_U = 0.62;	// its middle, of the disc's radius (just outside the stream's end: no dark neck, round d3)
static const float STREAM_LAND_W = 0.05;	// its width across the radius (Gaussian sigma, of the disc's radius)
static const float STREAM_LAND_TRAIL = 0.6;	// its reach round the rim downstream (radians, sigma) ...
static const float STREAM_LAND_HEAD = 0.2;	// ... and upstream
static const float STREAM_LAND_LUMPS = 1;	// the stream's lumps through it, of their strength in the stream

static float gSep = 0;	// from the hole to the companion's centre, r_s (main: Elite's own where it has it, else w575)
// The stream's curve in the disc's plane (e1 towards the companion, e2 ahead of it; r_s from the hole): from the inner
// Lagrange point p0 through p1 to p2 in the disc (streamHit, below).
void streamCurve(float outer, out float2 p0, out float2 p1, out float2 p2)
{
	float imp = iniRow(569).w;
	p0 = float2(iniRow(566).w, 0);
	p2 = (DISC_SKY ? SKY_STREAM_END : DISC_STREAM_END) * outer * edgeShapeC(cos(imp)) * float2(cos(imp), sin(imp));
	float2 mid = float2(iniRow(567).w, iniRow(568).w);
	// A star that ends short of its Lagrange point (0.43.448): the client's path is for the orbit's mean distance, and
	// on an eccentric orbit the star stands farther off for most of it (V1487 Aquilae at 1.45 of it: the surface at 667
	// ls, the point at some 300). The straight piece from the surface to the point then met the curve at a sharp bend
	// (the owner, ed_frame27797, seen from above). The whole curve is stretched
	// along its chord so that it starts at the surface: one bow, as far off the chord as before.
	float2 s0 = float2(gSep - iniRow(574).w, 0);
	if (s0.x > p0.x)
	{
		float2 c0 = p0 - p2, c1 = s0 - p2, m = mid - p2;
		float t = dot(m, c0) / dot(c0, c0);	// its middle: as far along the new chord ...
		float h = (c0.x * m.y - c0.y * m.x) * rsqrt(dot(c0, c0));	// ... and as far off it (r_s), as on the old one
		mid = p2 + t * c1 + h * float2(-c1.y, c1.x) * rsqrt(dot(c1, c1));
		p0 = s0;
	}
	p1 = 2 * mid - 0.5 * (p0 + p2);
}

// The stream's lumps at along (0 at the star, 1 at its end) and round radians on round the rim past its end, at time
// (seconds): about -1 to 1. The gas at the end moves STREAM_FLOW_FAST times as fast as the disc's there, towards the
// star slower with the square of the way (STREAM_FLOW_ROOT at the star: falling, it speeds up, and its lumps stretch);
// a lump keeps its identity the whole way (round d1: "gas flowing, no popping"). Some 20 minutes from the star to the
// disc, on the disc's clock (some 11 times the true orbits). Two noise scales: lumps of uneven size and spacing.
float streamLumps(float along, float round, float2 p0, float2 p1, float2 p2, float sigma, float time)
{
	float L = 0.5 * (length(p2 - p0) + length(p1 - p0) + length(p2 - p1));	// the curve's length, near enough
	float uE = DISC_SKY ? SKY_STREAM_END : DISC_STREAM_END;
	float vE = STREAM_FLOW_FAST * length(p2) * 6.2831853 / SKY_SWIRL_TURN * pow(uE / SKY_HOLE_IN, -1.5);	// r_s/s at the end
	float k0 = sqrt((1 - STREAM_FLOW_ROOT) / STREAM_FLOW_ROOT);
	float T = atan(along * k0) / (STREAM_FLOW_ROOT * k0) * L / vE + round * length(p2) / vE;	// its travel time to here
	float x = (T - time) * vE / (STREAM_FLOW_LUMP * sigma * STREAM_LOOK_END);
	return (0.75 * discNoise(float2(x, 0.5), 7) + 0.55 * discNoise(float2(0.41 * x + 7.3, 3.5), 7)) / 0.93;
}

// The gas stream that feeds the disc (client black_hole.rs `Stream`, rows w563 to w573): from the companion's inner
// Lagrange point it falls freely to the disc's rim, in the disc's plane, a curve drawn as a quadratic through its
// start, middle and end; its cross-section a Gaussian of width sigma, its optical depth straight across tau, which
// falls as the gas speeds up (the same gas per second through the same width). Out here light goes straight: the
// pixel's ray v through each of the curve's pieces, each adding its part (STREAM_BLEND, above). e1 from the hole to the companion in the
// disc's plane, e2 ahead of it; hole the hole's direction, x = r_s / r. Gives the electrons' optical depth along the
// ray, how far along it the stream is (r_s), the dilution of the star's light there times Thomson's phase
// (lit), the free-free optical depth in the three colours (ff, above) and the gas's temperature (Tg), the last three
// and the distance weighted by each piece's depth.
float streamHit(float3 v, float3 hole, float x, float3 e1, float3 e2, float outer, out float far, out float lit, out float3 ff, out float Tg)
{
	far = 0;
	lit = 0;
	ff = 0;
	Tg = 0;
	float l1 = iniRow(566).w;
	if (l1 <= outer)
		return 0;
	float2 p0, p1, p2;
	streamCurve(outer, p0, p1, p2);
	float pix = length(fwidth(v));
	float sigma = iniRow(570).w;
	float2 thin = 1 / max(float2(iniRow(571).w, iniRow(572).w), 1e-4);
	float3 H = hole / x;
	float3 n = cross(e1, e2);
	// Elite's star is a ball that ends short of its Lagrange point (a star that fills its lobe is drawn out to a
	// point there): the first piece runs straight from the ball's surface, a little inside it, to the point.
	float2 a = float2(max(gSep - iniRow(574).w, l1), 0);
	float3 C = H + e1 * gSep;	// the star's centre
	float Rst = iniRow(574).w, Ts = iniRow(573).w, rm = iniRow(560).w;
	float3 lam = STREAM_LAMBDA;
	float tsum = 0, lsum = 0, fsum = 0, Tsum = 0;
	float3 ffsum = 0;
	const int N = 10;
	[loop] for (int i = 0; i <= N; i++)
	{
		float u = (float)i / N;
		float2 b = (1 - u) * (1 - u) * p0 + 2 * u * (1 - u) * p1 + u * u * p2;
		float3 A = H + e1 * a.x + e2 * a.y;
		float3 d = e1 * (b.x - a.x) + e2 * (b.y - a.y);
		a = b;
		float L = length(d);
		if (L <= 0)
			continue;
		float3 dh = d / L;
		float c = dot(dh, v);
		float sn = sqrt(max(1 - c * c, 1e-6));	// the sine of the angle between the ray and the piece
		float ad = dot(A, dh);
		float t = (dot(A, v) - c * ad) / (sn * sn);	// along the ray, where it passes the piece's line closest
		float s0 = c * t - ad;	// along the piece from A, the same place
		// Ballistic focusing (round g4): the stream's height shrank from its width at L1 to the rim's height by the
		// impact; since round g29 it is the look's (STREAM_LOOK_*, above). The cross-section an elliptic Gaussian,
		// its column straight down tau_face (the same gas per second through the same width).
		float along = max(i - 1 + clamp(s0, 0, L) / L, 0) / N;
		float sw = sigma * lerp(STREAM_LOOK_ROOT, STREAM_LOOK_END, along);	// the look's width (above)
		// the lumps (streamLumps, above), from 0.05 to 0.35 of the length, none where the stream is under some 4 px
		// wide (at 1000 ls "dashes"); its width swelling with them
		float fl = 0;
		if (DISC_SKY)
		{
			fl = streamLumps(along, 0, p0, p1, p2, sigma, iniRow(553).w) * smoothstep(0.05, 0.35, along)
				* smoothstep(1, 2, sw / (max(t, 1e-6) * pix));	// its width's sigma on the screen, pixels
			sw *= 1 + STREAM_WOBBLE * fl;
		}
		float sz = min(sw, max(3 * discAspect() * outer, 0.03 * sigma));
		if (DISC_SKY)	// from 0.6 of its length no higher than the disc's edge-on line (STREAM_TAPER)
			sz = lerp(sz, min(sz, STREAM_TAPER * SKY_FLOOR * outer), smoothstep(0.6, 1, along));
		// in the cross-section (xc across in the plane, zc up): the ray's trace runs along w from o, the closest point
		float3 zc = normalize(n - dh * dot(n, dh));
		float3 xc = cross(dh, zc);
		float3 off = v * t - A - dh * s0;
		float2 o = float2(dot(off, xc), dot(off, zc));
		float3 up = (v - c * dh) / sn;
		float2 w = float2(dot(up, xc), dot(up, zc));
		float2 m = 1 / float2(sw * sw, sz * sz);
		float uu = dot(w * w, m), ou = dot(o * w, m);
		float l0 = -ou / uu;	// along the trace, where the gas is densest
		float g = exp(-0.5 * (dot(o * o, m) - ou * ou / uu));
		float sl = rsqrt(uu) / sn;	// the column's width along the ray (a ray along the piece runs longer through it)
		float tl = t + l0 / sn;	// its middle along the ray
		if (tl <= 0)
			continue;
		float tau = g * sl / (sz * lerp(thin.x, thin.y, along));
		if (DISC_SKY)	// the lumps, and the end's gas denser (STREAM_LIFT)
			tau *= exp(STREAM_FLOW * fl) * lerp(1, STREAM_LIFT, smoothstep(0.4, 0.8, along));
		// the part of it this piece's window holds (above)
		float sm = s0 + c * l0 / sn;
		float S = 1.4142136 * sqrt(c * c * sl * sl + STREAM_BLEND * STREAM_BLEND * sw * sw);
		tau *= 0.5 * (erfApprox((L - sm) / S) + erfApprox(sm / S));
		// it rises out of the star's surface: nothing inside the ball, all of it two widths out; at the rim it ends
		// in the last piece's window (DISC_STREAM_END)
		float3 Q = A + dh * clamp(sm, 0, L);
		float dc = length(Q - C);
		tau *= saturate((dc - Rst) / (2 * sw));
		if (DISC_SKY)
			tau *= 1 - smoothstep(SKY_STREAM_FADE, 1, along);
		float ca = sqrt(saturate(1 - Rst * Rst / (dc * dc)));
		float W = 0.5 * (1 - ca);
		float Tp = sqrt(sqrt(W)) * Ts;
		tsum += tau;
		lsum += tau * W * thomson(dot(Q - C, v) / dc, ca);
		fsum += tau * tl;
		Tsum += tau * Tp;
		// free-free (above): tau_face exp(-q/2) / sigma_z, sigma_z in m
		if (rm > 0 && Tp > 0)
			ffsum += tau * STREAM_FF * lam * lam * lam * rsqrt(Tp) * (1 - exp(-14388 / (lam * Tp))) * g / (lerp(thin.x, thin.y, along) * sz * rm);
	}
	if (tsum > 0)
	{
		lit = lsum / tsum;
		far = fsum / tsum;
		Tg = Tsum / tsum;
		ff = ffsum * (1 + freeBound(Tg));
	}
	return tsum;
}

// The wedge the atmosphere is integrated in (round g4, 2026-12-12): |z| <= hr R inside the outer radius (bodyMarch
// passes DISC_BODY_TOP scale heights for hr). A straight ray (O the camera from the hole, r_s) runs inside it over
// the length L; tin where it enters, pm where it leaves it for the last time. Light bends only near the hole: out at
// the rim straight rays are exact enough.
bool discBody(float3 O, float3 v, float3 n, float hr, float outer, out float tin, out float L, out float3 pm)
{
	tin = 0; L = 0; pm = 0;
	float on = dot(O, n), vn = dot(v, n), ov = dot(O, v), oo = dot(O, O);
	// inside the cylinder R <= outer
	float Ar = 1 - vn * vn, Br = 2 * (ov - on * vn), Cr = oo - on * on - outer * outer;
	float dr = Br * Br - 4 * Ar * Cr;
	if (Ar < 1e-10 || dr <= 0)
		return false;
	float sr = sqrt(dr);
	float r1 = max((-Br - sr) / (2 * Ar), 0), r2 = (-Br + sr) / (2 * Ar);
	if (r2 <= r1)
		return false;
	// inside the wedge (p.n)^2 (1 + hr^2) - hr^2 |p|^2 <= 0
	float k = 1 + hr * hr;
	float A = vn * vn * k - hr * hr, B = 2 * (on * vn * k - hr * hr * ov), C = on * on * k - hr * hr * oo;
	float dw = B * B - 4 * A * C;
	float a0 = r1, a1 = r2, b0 = 0, b1 = 0;	// up to two stretches
	if (A > 0)
	{
		if (dw <= 0)
			return false;
		float sw = sqrt(dw);
		a0 = max(r1, (-B - sw) / (2 * A));
		a1 = min(r2, (-B + sw) / (2 * A));
	}
	else if (dw > 0)
	{
		float sw = sqrt(dw);
		a1 = min(r2, (-B + sw) / (2 * A));	// A < 0: this root is the smaller
		b0 = max(r1, (-B - sw) / (2 * A));
		b1 = r2;
	}
	float la = max(a1 - a0, 0), lb = max(b1 - b0, 0);
	L = la + lb;
	if (L <= 0)
		return false;
	tin = la > 0 ? a0 : b0;
	pm = O + v * (lb > 0 ? b1 : a1);	// (round g6: where the ray leaves it for the last time)
	return true;
}

// The sheet's atmosphere (round g6, 2026-12-12): the gas stands in hydrostatic balance over the midplane, its
// density exp(-z^2 / 2H^2) with H = h R (h = H/R, w562), times the rim's thinning (rimTaper, above); its optical depth
// straight through is the sheet's, DISC_RIM times the taper. Seen edge on, a ray at height z crosses ~R/H scale heights of it,
// so the gas is opaque up to some 3.5 H and its edge is soft (tau falls tenfold over about one H): a band some 0.15
// of the radius high with no hard top or bottom, whose ends round off where the rim thins (round g5's solid
// photosphere slab read as a plank). Integrated along the straight ray inside |z| <= DISC_BODY_TOP H, the trapezoid
// rule over DISC_BODY_STEPS steps (a step stays under one H across the ray: exact to a part in 1e3 for the Gaussian).
// Returns the optical depth; pph where the light seen along the ray comes from (each step weighted by what of its
// light gets out to the camera, exp(-tau before it) (1 - exp(-its tau)): about tau = 1 in the opaque gas, the
// middle of the thin gas, and no jump between them: the point where tau passes 1 jumped there, a dark arc round the
// band's end, round g7), tph its distance along the ray, nph the atmosphere's outward normal there (minus the
// density's gradient).
// A ball's view factor from a surface whose normal lies at cos c to the ball's centre, s = R*/d (round g6): exact where
// the whole ball stands over the surface's horizon (s^2 c) or under it (0); between them s (c + s)^2 / 4 (smooth, with
// the right value and slope at both ends, within 10 % of the exact half ball at c = 0), scaled to the exact half
// ball, (asin(s) - s sqrt(1 - s^2)) / pi, at c = 0. The rim's wall towards the star gets all of it. Used only to
// add light (round g6c): the rim is no wall but a soft thinning of the gas, and the far rim still sees most of the
// star over and under the disc (the disc spans some 3 degrees seen from there, the star 31): its gas is not in a
// shade (round g6b drew the far end of the band edge on black, a notch).
float ballView(float c, float s)
{
	float hb = max(asin(s) - s * sqrt(1 - s * s), 0) / LENS_PI;
	if (c >= s)
		return s * s * c;
	if (c <= -s)
		return 0;
	float f = s * (c + s) * (c + s) / 4;
	float r = hb / max(s * s * s / 4, 1e-12);
	return f * (c < 0 ? r : lerp(r, 1, c / s));
}

static const float DISC_BODY_TOP = 5;	// in units of hr R: past the photosphere (some 3.5 H)
static const int DISC_BODY_STEPS = 40;

// ln of the atmosphere's density at p (but a constant): 2 ln(e) for the rim's thinning, - u^2 / 2 - ln(H)
float bodyLnRho(float3 p, float3 n, float h, float outer)
{
	float z = dot(p, n);
	float3 rr = p - n * z;
	float R = max(length(rr), 1e-3 * outer);
	float oe = outer * edgeShape(p, n);
	float Hz = h * max(R, 0.02 * outer);
	float u = z / Hz;
	return log(max(rimColumn(R / oe), 1e-6)) - 0.5 * u * u - log(Hz);
}

float bodyMarch(float3 O, float3 v, float3 n, float h, float outer, out float tph, out float3 pph, out float3 nph)
{
	tph = 0; pph = 0; nph = n;
	float t0, L;
	float3 pend;
	if (!discBody(O, v, n, DISC_BODY_TOP * h, outer * DISC_FRINGE_OUT, t0, L, pend))
		return 0;
	float t1 = dot(pend - O, v);
	float ds = (t1 - t0) / DISC_BODY_STEPS;
	if (ds <= 0)
		return 0;
	float tau = 0, wsum = 0;
	float3 psum = 0;
	[loop] for (int i = 0; i <= DISC_BODY_STEPS; i++)
	{
		float t = t0 + ds * i;
		float3 p = O + v * t;
		float z = dot(p, n);
		float R = sqrt(max(dot(p, p) - z * z, 0));
		float oe = outer * edgeShape(p, n);
		float Hz = h * max(R, 0.02 * outer);
		float u = z / Hz;
		float dtau = DISC_RIM * rimColumn(R / oe) * exp(-0.5 * u * u) * 0.3989423 / Hz * ds * (i == 0 || i == DISC_BODY_STEPS ? 0.5 : 1);
		// what of this step's light reaches the camera: where the seen light comes from
		float w = exp(-tau) * (1 - exp(-dtau));
		psum += p * w;
		wsum += w;
		tau += dtau;
	}
	if (tau <= 0 || wsum <= 0)
		return 0;
	pph = psum / wsum;
	tph = dot(pph - O, v);
	// the outward normal: minus the gradient of ln(rho), taken by central differences a fifth of the local scale
	// height apart (the tide's outline and the rim's taper make the exact one long)
	float zq = dot(pph, n);
	float dq = 0.2 * h * max(length(pph - n * zq), 0.02 * outer);
	float3 g = float3(
		bodyLnRho(pph + float3(dq, 0, 0), n, h, outer) - bodyLnRho(pph - float3(dq, 0, 0), n, h, outer),
		bodyLnRho(pph + float3(0, dq, 0), n, h, outer) - bodyLnRho(pph - float3(0, dq, 0), n, h, outer),
		bodyLnRho(pph + float3(0, 0, dq), n, h, outer) - bodyLnRho(pph - float3(0, 0, dq), n, h, outer));
	nph = dot(g, g) > 0 ? -normalize(g) : n;
	return tau;
}

// The disc's corona (round g4c, 2026-12-12): an X-ray heated disc carries a hot, optically thin atmosphere above it
// (the accretion disc corona, seen in eclipsing sources such as 4U 1822-371, up to half the disc's radius wide and
// some 0.2 of it high), and at a tenth of Eddington the outer disc drives a Compton-heated wind (Begelman, McKee &
// Shields 1983; HIP 63835 B's rim lies at ~0.23 of the Compton radius). Its electrons scatter the star's light
// (albedo 1): a faint glow with no edge round the disc, which shows most where the ray runs along the layer.
// Drawn as one flattened Gaussian cloud about the hole, DISC_CORONA_R and DISC_CORONA_Z of the outer radius (its
// 1/e^(1/2) sizes), with the optical depth DISC_CORONA_TAU straight through its middle: the line integral is exact
// (an erf), so it cannot band (16 samples along the ray did, round g4).
static const float DISC_CORONA_TAU = 0.03;
static const float DISC_CORONA_R = 0.7;
static const float DISC_CORONA_Z = 0.15;

// the corona's optical depth along the ray from t0 to t1 (O the camera from the hole, r_s)
float coronaTau(float3 O, float3 v, float3 n, float outer, float t0, float t1)
{
	float ir = 1 / (DISC_CORONA_R * outer), iz = 1 / (DISC_CORONA_Z * outer);
	float vn = dot(v, n), on = dot(O, n);
	// p^T M p with M = ir^2 (1 - n n^T) + iz^2 n n^T, p = O + v t: a t^2 + 2 b t + c
	float a = ir * ir * (1 - vn * vn) + iz * iz * vn * vn;
	float b = ir * ir * (dot(O, v) - on * vn) + iz * iz * on * vn;
	float c = ir * ir * (dot(O, O) - on * on) + iz * iz * on * on;
	float e = 0.5 * (c - b * b / a);
	if (e > 30)
		return 0;
	float k = sqrt(0.5 * a), m = b / a;
	float path = exp(-e) * 0.8862269 / k * (erfApprox(k * (t1 + m)) - erfApprox(k * (t0 + m)));	// sqrt(pi)/2
	return DISC_CORONA_TAU * path * iz * 0.3989423;	// over sqrt(2 pi) Z: the middle's column is DISC_CORONA_TAU
}

// The point of the disc's plane (from the hole, r_s) a ray stands for, O the camera from the hole: where it crosses
// the plane, the plane at least `least` (SKY_FLOOR) open to it (so edge on the disc is an ellipse SKY_FLOOR thin), how open the
// plane is, and whether the point lies before the camera (edge on: towards the hole, or anywhere from within the
// disc's radius, outer, where the gas lies all round the horizon).
float3 skyPoint(float3 O, float3 v, float3 axis, float outer, float least, out float open, out bool ok)
{
	float vn = dot(v, axis);
	open = max(abs(vn), least);
	float on = dot(O, axis);
	ok = abs(vn) >= least ? on * vn < 0 : dot(v, O) < 0 || dot(O, O) - on * on < outer * outer;
	float3 pc = O - v * dot(O, v);
	float3 m = cross(v, axis);
	float sm = length(m);
	if (sm < 1e-4)
		return pc;
	m /= sm;
	float3 sk = cross(m, v);
	return dot(pc, m) * m + cross(axis, m) * (dot(pc, sk) / (vn > 0 ? -open : open));
}

// The gas turning (2026-12-13, the owner on 0.43.399: "Is the disk animated? Does it move?", then "Try the subtle
// moving"; blind rounds m1 to m6, ed-captures/blackhole/loop-log.md). Soft lumps in the glow turn with the gas round
// the hole, a turn in SKY_SWIRL_TURN at the gas's inner edge (SKY_HOLE_IN) and slower outwards by Kepler's 3/2 power,
// so the faster gas inside shears each lump into a trailing arc. Some 11 times the true orbits (17 minutes at that
// edge, 5 hours at the rim): at their own speed nothing would be seen to move. As discTurbulence: two layers whose
// lifetimes (20 s times a power of 2) lie round SKY_SWIRL_LIFE of the local orbit, each born unsheared twice in its
// lifetime and fading in and out, the mix scaled back to one layer's contrast (no breathing as the weights change).
// A slower noise fades the bright lumps along their length (round m5: unbroken, "a soft two-armed spiral", an "O" at
// 206 ls), and the darker lanes carry the structure (round m3: "cloud with dust lanes, the nearest to the galaxy
// band's rifts"). The rounds: lumps living a whole orbit wound into rings ("a fingerprint", "the vinyl record", m2);
// twice as strong, "a spinning drain ... like a screensaver" (m1); small deep rifts "a dark almond, a second hole" and
// "boiling smoke" (m4, m5); the winner "slow weather turning ... the hole sits in gas rather than in a drawn pattern".
static const float SKY_SWIRL_CELLS = 18;	// lumps round the disc (a multiple of 3: the slower noise has a third)
static const float SKY_SWIRL_RADIAL = 2.5;	// lumps per e-fold of the radius
static const float SKY_SWIRL_LIFE = 0.33;	// a layer's lifetime, of the local orbit
static const float SKY_SWIRL_BREAK = 0.9;	// how much the slower noise fades the bright lumps
static const float SKY_SWIRL_LUMP = 0.08;	// the glow's light times exp(this n) where the noise n is above 0 ...
static const float SKY_SWIRL_LANE = 0.22;	// ... and exp(this n) where it is below
static const float SKY_SWIRL_INNER = 0.2;	// this much of it near the hole (to 0.2 of the radius, all of it from 0.35)
static const float SKY_SWIRL_OUT = 0.55;	// fading out from this share of the radius to 0.25 more

// The lumps' pattern at u (of the disc's radius) and azimuth az (anticlockwise about the axis, as the gas turns), at
// time (seconds): about -1 to 1, its bright side faded along its length.
float skySwirl(float u, float az, float time)
{
	float omega = 6.2831853 / SKY_SWIRL_TURN * pow(max(u, 0.5 * SKY_HOLE_IN) / SKY_HOLE_IN, -1.5);
	const float P0 = 20;
	float jf = log2(max(SKY_SWIRL_LIFE * 6.2831853 / omega / P0, 1));
	float j0 = floor(jf), w = jf - j0;
	float lr = log(max(u, 1e-3));
	float sum = 0, ww = 0;
	[unroll] for (int a = 0; a < 2; a++)
	{
		float j = j0 + a;
		float P = P0 * exp2(j);
		float turn = 6.2831853 / P;	// the layer's own rate: only the difference to it shears
		[unroll] for (int i = 0; i < 2; i++)
		{
			float age = frac(time / P + 0.5 * i + 0.37 * j) * P;
			float psi = az - frac(time * turn / 6.2831853) * 6.2831853 - (omega - turn) * age;
			float2 q = float2(lr * SKY_SWIRL_RADIAL + 17 * j + 5 * i, psi * (SKY_SWIRL_CELLS / 6.2831853));
			float n = discNoise(q, SKY_SWIRL_CELLS);
			float m = 0.5 + 0.5 * discNoise(float2(q.x * 0.5 + 7, q.y / 3), SKY_SWIRL_CELLS / 3);
			float k = (a == 0 ? 1 - w : w) * (1 - abs(2 * age / P - 1));
			sum += k * (n > 0 ? n * (1 - SKY_SWIRL_BREAK + SKY_SWIRL_BREAK * m) : n);
			ww += k * k;
		}
	}
	return sum * rsqrt(max(ww, 1e-6));
}

// The glow's light along the disc's radius (u: 1 at the tide's outline): light only, as a star's glow is, it hides
// nothing. As Elite's own glows run (the star's corona into its bloom, the skybox's galaxies; round s4): a small
// nucleus and a concentrated core falling exponentially into a long shallow wing (e-fold per SKY_WING of the radius)
// that fades out over 0.85 to 1.15 of the radius, and a faint halo past the tide's edge. A Gaussian read as "a
// defocused ball" (round s3), the core rounded over 0.15 of the radius as one again (s5), a fuller wing as "a frosted
// lens" at 206 ls (s6).
static const float SKY_WING = 0.4;
float skyCorona(float u)
{
	return 0.8 * (exp(-u / SKY_WING) + 0.3 * exp(-u * u / 0.0064)) * (1 - smoothstep(0.85, 1.15, u))
		+ 0.1 / (1 + u * u * u / 0.34);
}

// The picture's hole: its r_s / r, and the disc's outer edge in its r_s. x the true r_s / r, edge the disc's edge in
// true r_s.
float2 skyHole(float x, float edge)
{
	float q = min(edge / SKY_HOLE_OUTER, SKY_HOLE_SCALE) * x * LENS_B_CRIT / sin(SKY_HOLE_MAX), t = x * LENS_B_CRIT / sin(SKY_HOLE_MAX);
	q *= q; q *= q;
	t *= t; t *= t;
	float xh = min(pow(q * q / (1 + q * q) + t * t, 0.125) * sin(SKY_HOLE_MAX) / LENS_B_CRIT, 0.5);
	return float2(xh, x * edge / xh);
}

// The disc's light bent round the picture's hole (the owner, 2026-12-18, with three pictures of the far side arched over
// the shadow and its underside's image below: "I was missing the light bending of the acc. disk"): the far side's gas
// seen where its photons come from, a thin sheet of light that hides nothing. Summed over the photon's first crossing
// of the plane where that is behind the hole (the arch over the shadow) and its second (the image of the underside,
// below it, SKY_ARCH_UNDER as bright); the third, the ring that circled the hole, is the soft ring drawn already
// (traced, "a dotted 1-px ring", round h7). x = r_s / r of the picture's hole, n the plane's axis, outer the disc's
// edge in the picture's r_s. even: 1 edge on, where the two images are drawn alike (the wide one flipped from one side
// of the hole to the other as the ship crossed the plane), 0 from 3 SKY_FLOOR. um: the light's mean place, of the disc's radius (its colour).
static const float SKY_ARCH = 1.0;	// its light, of the glow's
static const float SKY_ARCH_UNDER = 0.5;
static const float SKY_ARCH_BEHIND = 0.6;	// the bent light fades in from the hole's sides to this far behind it (the cosine from the camera's side)
static const float SKY_ARCH_IN = 6;	// the gas within this many of the picture's r_s of the hole is drawn bent, easing to
static const float SKY_ARCH_OUT = 14;	// the straight glow by this many (all of the far side bent, the disc seen from
	// inside it stood twice in the sky with a hard horizon, 1.95 ls from GRS 1915+105)
static const float SKY_ARCH_FAR = 7;	// none of it past this many of the shadow's radii on the sky (that gas's image ends there)
// The share of the gas's light R of the picture's r_s from the hole that stays where the glow is thinned (deep in the
// disc, SKY_NEAR_RING): brightest at the gas's inner edge and falling outwards (even out to reach.x, the inner disc and
// its bent light were a pale ring of one brightness with an outer edge, 0.43.443).
static const float SKY_ARCH_FALL = 1;
float skyNearShare(float R, float2 reach)
{
	return (1 - smoothstep(reach.x, reach.y, R)) * pow(min(1, 4.5 / max(R, 1e-3)), SKY_ARCH_FALL);
}
float4 skyArch(float3 v, float3 H, float x, float3 n, float outer, float2 reach, float even, out float um)
{
	um = 0;
	float4 f = 0;
	float ct = dot(v, H);
	float3 e = v - H * ct;
	float st = length(e);
	if (st < 1e-6)
		return f;
	e /= st;
	float3 c = -H;	// from the hole to the camera
	float B = st / (x * sqrt(1 - x));
	float phi1 = atan2(-dot(n, c), dot(n, e));
	if (phi1 <= 0)
		phi1 += LENS_PI;
	float2 s = float2(x, sqrt(max(1 / (B * B) - x * x * (1 - x), 0)) * (ct > 0 ? 1 : -1));
	float phi = 0;
	float mid = 0.5 * (1 + SKY_ARCH_UNDER), in2 = 0.5 * (3 + reach.x);	// edge on (even) the two images alike
	[loop] for (int k = 0; k < 2; k++)
	{
		if (!discCoast(s, phi, phi1 + k * LENS_PI))
			break;	// gone off to infinity, or into the hole
		float3 at = c * cos(phi) + e * sin(phi);
		float behind = k == 0 ? smoothstep(0, SKY_ARCH_BEHIND, -dot(at, c)) : 1;	// the near side: drawn along the straight ray
		if (behind <= 0)
			continue;
		float R = 1 / s.x;
		float3 t = (e * cos(phi) - c * sin(phi)) - at * (s.y / s.x);
		float mu = abs(dot(normalize(t), n));
		float u = R / (outer * edgeShape(at, n));
		float g = skyCorona(u) * smoothstep(3, 4.5, R) * pow(max(mu, SKY_FLOOR), -SKY_SLANT) * (k == 0 ? behind * lerp(1, mid, even) : lerp(SKY_ARCH_UNDER, mid, even))
			* (1 - smoothstep(k == 0 ? lerp(reach.x, in2, even) : lerp(3, in2, even), reach.y, R));	// the second image fades from its inner edge: no crisp rim
		float share = skyNearShare(R, reach);
		float2 gs = g * float2(1 - share, share);
		f += k == 0 ? float4(gs, 0, 0) : float4(0, 0, gs);
		um += g * u;
	}
	um /= max(dot(f, 1), 1e-30);
	return f;
}

// The gas's colour (luminance 1) at u of the disc's radius round a companion too cool to light it: that of its own
// temperature there, heated by friction and by the inner disc's X-rays, so blue-white inside and orange at the rim
// (2026-12-17, the owner at GRS 1915+105: "The disk is white while the star next to it is orange-ish"; before, one
// colour for all of it, that of a quarter of the way out).
float3 gasColour(float u, float ts, float edge)
{
	float R = max(u, 0.02) * edge;
	float T = ts * pow(R, -0.75), Ti = iniRow(561).w * rsqrt(R);
	float3 b = blackbody(sqrt(sqrt(T * T * T * T + Ti * Ti * Ti * Ti)));
	return b / max(dot(b, float3(0.2125, 0.7154, 0.0721)), 1e-30);
}

// o1 (edcas.ini ResourceEdcasDisc): the pixel's colour again and, where the disc hides what lies behind it, how far
// along the ray it is, in light seconds (0: no disc): what edcas_disc_over.hlsl puts the disc among Elite's bodies by.
// The picture's own way for the temporal anti-aliasing (o2, edcas.ini ResourceEdcasHoleWay; 0.43.446). In supercruise
// Elite keeps the camera in the cockpit and moves the world past it, so the filter's camera rows hold the turn only
// (as for planets, edcas_taa_planet.hlsl): a hole 1.75 ls off slid 3.7 px a frame past the stars, the filter read the
// kept picture at the turn's place, and the hole's rim came out in 8 px blocks (the owner, 2026-12-18, captures 18784
// to 18786). T is the way the hole's centre came since the frame before, in metres (its direction times its distance,
// this frame's and the frame before's, both in the sky's axes); a point invD (1 / metres) along the ray v was that
// much to the side, turned into pixels by the ray's change from pixel to pixel (gx, gy).
float2 holeWay(float3 v, float3 gx, float3 gy, float3 T, float invD)
{
	float3 d = (T - v * dot(v, T)) * invD;
	float a = dot(gx, gx), b = dot(gx, gy), c = dot(gy, gy), det = a * c - b * b;
	if (det < 1e-30)
		return 0;
	return clamp(float2(c * dot(d, gx) - b * dot(d, gy), a * dot(d, gy) - b * dot(d, gx)) / det, -16, 16);
}

void main(float4 v0 : TEXCOORD1, float v1 : TEXCOORD3, out float4 o0 : SV_Target0, out float4 o1 : SV_Target1, out float4 o2 : SV_Target2)
{
	float3 v = normalize(v0.xyz);
	float3 dir;
	o0 = float4(0, 0, 0, 1);
	o1 = 0;
	o2 = 0;
	float3 vgx = ddx(v), vgy = ddy(v);
	float far = 0;
	float4 disc = iniRow(551);
	float3 glow = 0;
	// Elite's sky shader for three lensing bodies (y553 = 3, set by its override) has the hole in any of its three
	// slots, rows 18 to 20 and 21 to 23 (the owner's HIP 63835 B in the third, the first two at 0: ed_frame34983):
	// the strongest one is the lens. The shader for one has only the first.
	float3 hole = cb2[18].xyz;
	float rs = cb2[21].x;
	if (iniRow(553).y > 2.5)
	{
		if (cb2[22].x > rs) { hole = cb2[19].xyz; rs = cb2[22].x; }
		if (cb2[23].x > rs) { hole = cb2[20].xyz; rs = cb2[23].x; }
	}
	float rsm = iniRow(560).w;
	float through = 1;
	DiscHit hit;
	bool fed = disc.w < 2.5;
	// The thin sheet (the released disc) with no flared surface of its own (aspect 0, the flared sheet of 0.43.386
	// read as a lozenge from afar): the disc's thickness is its atmosphere (bodyMarch, H/R from w562).
	float aspect = 0;
	float3 axis = normalize(iniRow(552).xyz);
	// the stream, and with the companion's place the tide's outline
	float3 star = float3(iniRow(563).w, iniRow(564).w, iniRow(565).w);
	gSep = iniRow(575).w;
	// The companion where Elite draws it (2026-12-18, client 0.43.447). The client works its place out from the journal's
	// orbit and one rotation measured at HIP 63835 (black_hole.rs SKY_FROM_ROOT); at V1487 Aquilae that put it 48
	// degrees from Elite's star and 14 degrees off the orbit's plane, and the stream rose from empty sky as a capped
	// stub (the owner, ed_frame28216: "The drain from the star is bugged"). Elite's frame constants hold the lit star's
	// centre from the camera in metres (cb1[125].yzw; the camera's axes, cb1[64..66] its rows in
	// the sky's) and the hole's lens slots (cb1[74..79], the sky's cb2[18..23]): the star from the hole, all from one
	// frame. Taken only where it is the journal's companion, by its distance from the hole (within a quarter); the
	// disc's axis is then turned the least way that has the star in the disc's plane. Not by cb1[126].x (0.43.447 to
	// 0.43.448 asked for the star's radius there within a tenth): that row is another body's at times, a planet's
	// 44 081 km in ed_frame19003 with the star's place still in cb1[122], and in every such frame the disc and the
	// stream went back to the journal's place, 48 degrees off: the temporal anti-aliasing drew the jump as jagged
	// streaks "in a rhythm" (the owner, ed_frame19215). Nor from cb1[122].xyz (0.43.447 to 0.43.449): the same place in
	// the cockpit's captures, but from the outside camera of ed_frame34289 another one, 3.55e11 m from the hole where
	// cb1[125].yzw gives the journal's 2.17e11: the distance test failed and the stream stood at the journal's place.
	{
		float3 hw = cb1Was[74].xyz, m0 = cb1Was[64].xyz, m1 = cb1Was[65].xyz, m2 = cb1Was[66].xyz, sc = cb1Was[125].yzw;
		float xw = cb1Was[77].x;
		if (iniRow(553).y > 2.5)
		{
			if (cb1Was[78].x > xw) { hw = cb1Was[75].xyz; xw = cb1Was[78].x; }
			if (cb1Was[79].x > xw) { hw = cb1Was[76].xyz; xw = cb1Was[79].x; }
		}
		// STARPLACE
		if (rsm > 0 && xw > 0 && gSep > 0 && dot(star, star) > 0.5)
		{
			float3 sep = (sc.x * m0 + sc.y * m1 + sc.z * m2) / rsm - hw / xw;
			float d = length(sep);
			if (abs(d - gSep) < 0.25 * gSep)
			{
				star = sep / d;
				gSep = d;
				axis = normalize(axis - star * dot(axis, star));
			}
		}
	}
	// The shadow's distance in light seconds for edcas_disc_over.hlsl, negative where the hole stands behind the companion
	// (its centre farther than the star's): the star's glow layers stay over it then (2026-12-13, below)
	float holeLs = rsm > 0 && rs > 0 ? rsm / rs / 299792458.0 : 0;
	if (rs > 0 && gSep > 0 && length(star * gSep + hole / rs) < 1 / rs)
		holeLs = -holeLs;
	// Before the companion, the shadow's depth is SHADOW_LS at least (and no more than half way to the star's surface):
	// near the hole its own distance made the temporal anti-aliasing move the shadow's kept picture by the ship's way
	// and the glow's beside it, painted on the sky, by the turn alone, 8 px block by block: a jagged edge (ed_frame46355,
	// 332 km out at 30 km/s). At 0.5 ls that way is a 500th of a pixel a frame. (No farther: what lies between the hole
	// and this depth is drawn over the shadow.)
	else if (rs > 0 && gSep > 0)
		holeLs = max(holeLs, min(SHADOW_LS, 0.5 * (length(star * gSep + hole / rs) - iniRow(574).w) * rsm / 299792458.0));
	// The shadow alone (z553 = 1: edcas.ini runs the sky's draw first so, with the depth test off). Close to a star
	// Elite lays the star's depth down before the sky (ed_frame43580, event 1300: its sphere, depth only), so the sky's
	// shader never ran where the star stands and the restore pass had no shadow to put over it: the owner, "the black
	// hole disappears when the star is behind it". Its pixels go on below to the sky's own light in the shadow (the near
	// side's gas, the ring, the stream), the rest leave at once: over the star the shadow was black, and where the hole
	// stood half before the star a hard cut ran through it along the star's edge (the owner on 0.43.404, ed_frame65860).
	if (iniRow(553).z > 0.5)
	{
		o1 = 0;
		float3 dh;
		if (!(DISC_SKY && SKY_HOLE && fed && disc.x > 0.5 && rs > 0 && holeLs != 0)
			|| lensDir(v, hole, skyHole(rs, disc.z).x, dh))
			return;
	}
	// the hole's centre's way since the frame before (holeWay); none over a twentieth of its distance (a jump, another slot)
	float3 holeT = 0;
	{
		float3 hw = cb2Was[18].xyz;
		float rw = cb2Was[21].x;
		if (iniRow(553).y > 2.5)
		{
			if (cb2Was[22].x > rw) { hw = cb2Was[19].xyz; rw = cb2Was[22].x; }
			if (cb2Was[23].x > rw) { hw = cb2Was[20].xyz; rw = cb2Was[23].x; }
		}
		if (rsm > 0 && rs > 0 && rw > 0)
		{
			float3 t = hw * (rsm / rw) - hole * (rsm / rs);
			// ... and none under a 100 000th of it, easing in to three times that (0.43.448): the two places are floats,
			// so their difference steps by some 1e-7 of the distance (2 to 4 km at 106 ls) however slowly the ship
			// flies, zero for many frames and then one step. A way that small is a 50th of a pixel on the hole.
			float part = sqrt(dot(t, t)) * rs / rsm;
			if (part < 0.05)
				holeT = t * smoothstep(1e-5, 3e-5, part);
		}
	}
	// VIEW
	float streamAlpha = 0, streamFar = 0;
	float3 streamLight = 0, starSurf = 0;
	float skyTau = 0, skyLit = 0;	// the stream's depth and lighting for the glow (DISC_SKY)
	// The exposure is the star's own (round g17, 2026-12-12): where the companion heats the whole sheet past white,
	// the disc and the stream are drawn at their true radiance beside the star as Elite draws it (its surface's
	// level with the far star's dimming, above): face, the level of the sheet's star-lit face at the hole's place, is
	// the star's level times their blackbodies' ratio (T0 against T*). Held lower (0.15 to 0.3 of the scene's scale,
	// rounds g8 to g16) the disc stood some 4 times too dark beside its star and caught none of the game's bloom:
	// "a matte painted sheet". A disc round a cool companion keeps the released brightness.
	// T0: the temperature the companion heats the sheet to at the hole's place (0 without a companion's radius);
	// face 0 where it cannot be worked out (no separation): the released brightness then.
	float T0 = 0, face = 0, faceSky = 0;
	{
		float Rs = iniRow(574).w;
		float s0 = saturate(Rs / max(gSep, 1));
		if (fed && Rs > 0)
			T0 = iniRow(573).w * sqrt(sqrt(max(asin(s0) - s0 * sqrt(1 - s0 * s0), 0) / LENS_PI));
		float sep = gSep;
		if (T0 > 6228 && Rs > 0 && sep > 0 && rs > 0)
		{
			float3 sc = float3(iniRow(563).w, iniRow(564).w, iniRow(565).w) * sep + hole / rs;	// the star from the camera
			float a = degrees(asin(saturate(Rs / max(length(sc), Rs))));
			float ap = pow(a, STAR_DIM_P);
			float Ts = iniRow(573).w;
			float shown = 0.437 * pow(Ts / 6228, 0.48) * ap / (ap + pow(STAR_DIM_A0, STAR_DIM_P));
			float ratio = dot(blackbody(T0), float3(0.2125, 0.7154, 0.0721)) / max(dot(blackbody(Ts), float3(0.2125, 0.7154, 0.0721)), 1e-30);
			face = ratio * shown * DISC_LOOK_EXPOSURE;
			float af = pow(max(a, SKY_FAR_DEG), STAR_DIM_P);
			faceSky = ratio * 0.437 * pow(Ts / 6228, 0.48) * af / (af + pow(STAR_DIM_A0, STAR_DIM_P)) * DISC_LOOK_EXPOSURE;
			float3 bs = blackbody(Ts);
			float ys = dot(bs, float3(0.2125, 0.7154, 0.0721));
			gTint = (ys + STAR_CHROMA * (bs - ys)) / max(bs, 1e-30);
		}
	}
	if (disc.x > 0.5 && rs > 0 && fed && dot(star, star) > 0.5)
	{
		float3 e1 = normalize(star - axis * dot(star, axis));
		float3 e2 = cross(axis, e1);
		gEdgeDir = e1;
		float4 k = float4(iniRow(576).w, iniRow(577).w, iniRow(578).w, iniRow(579).w);
		if (k.x > 0)
			gEdgeK = k;
		if (aspect > 0)
			gBulge = e1 * cos(DISC_BULGE_AT) + e2 * sin(DISC_BULGE_AT);
		float streamLit, streamTg;
		float3 streamFF;
		float streamEs = streamHit(v, hole, rs, e1, e2, disc.z, streamFar, streamLit, streamFF, streamTg);
		skyTau = streamEs;
		skyLit = streamLit;
		// the gas of the companion's surface, as bright as Elite shows a star of that temperature (below)
		float Ts = iniRow(573).w;
		float3 bb = blackbody(Ts);
		streamLight = bb * 0.437 * pow(Ts / 6228, 0.48) / max(dot(bb, float3(0.2125, 0.7154, 0.0721)), 1e-30);
		// a star-heated sheet: on the same true scale as the disc (below)
		if (aspect <= 0 && T0 > 6228 && face > 0)
			streamLight = drawn(bb) * (face / max(dot(blackbody(T0), float3(0.2125, 0.7154, 0.0721)), 1e-30));
		// The stream shines by the star's light it scatters (electrons, albedo 1, optically thin): its source function
		// is the mean intensity J = W I* times Thomson's phase (thomson, above), W = (1 - sqrt(1 - (R*/d)^2)) / 2 the dilution factor, 0.5 at the star's
		// surface, 0.18 at the disc's rim (round g5: twice that before).
		// and by its own free-free light (above): one layer, its source function (tau_es J + tau_ff B(Tg)) /
		// (tau_es + tau_ff); what it hides is taken in the middle colour
		starSurf = streamLight;
		float3 tt = streamEs + streamFF;
		streamAlpha = 1 - exp(-tt.g);
		float3 em = (1 - exp(-tt)) * (streamEs * streamLit + streamFF * blackbody(streamTg) / max(bb, 1e-30)) / max(tt, 1e-6);
		streamLight = starSurf * em / max(streamAlpha, 1e-6);
	}
	// The disc as a glow on the sky (DISC_SKY, above)
	if (DISC_SKY && fed && disc.x > 0.5 && rs > 0)
	{
		const float3 lum = float3(0.2125, 0.7154, 0.0721);
		float level;
		float3 col;
		if (face > 0)
		{
			// the star-lit face at the star's own exposure (face, above), in the star's colour as Elite draws it
			level = faceSky * SKY_EXPOSURE / DISC_LOOK_EXPOSURE;
			float3 b0 = drawn(blackbody(T0));
			col = b0 / max(dot(b0, lum), 1e-30);
		}
		else
		{
			// a cool companion: the released brightness of the gas a quarter of the way out
			float Rm = 0.25 * disc.z;
			float Tm = disc.y * pow(Rm, -0.75);
			float Ti = iniRow(561).w * rsqrt(Rm);
			Tm = sqrt(sqrt(Tm * Tm * Tm * Tm + Ti * Ti * Ti * Ti));
			float3 bm = blackbody(Tm);
			float lm = max(dot(bm, lum), 1e-30);
			level = DISC_SUN_SURFACE * lm * min(0.437 * pow(Tm / 6228, 0.48) / (DISC_SUN_SURFACE * lm), 1);
			col = bm / lm;
		}
		// the picture's hole (SKY_HOLE): r_s / r of a hole SKY_HOLE_OUTER of its r_s inside the disc's edge
		float2 ph = SKY_HOLE ? skyHole(rs, disc.z) : float2(rs, SKY_HOLE_OUTER);
		float xh = ph.x, holeIn = 3 / ph.y;	// holeIn: the gas's inner edge, of the disc's radius
		float pix = length(fwidth(v));
		float3 dd;
		bool seen = lensDir(v, hole, rs, dd);
		bool inHole = false;
		if (SKY_HOLE)
		{
			float3 dh;
			inHole = !lensDir(v, hole, xh, dh);
		}
		float3 light = 0;
		float th = acos(clamp(dot(v, hole), -1, 1));	// from the hole, and the picture's shadow's radius, on the sky
		float ts = lensShadow(xh);
		float hs = max(0.5 * SKY_HOLE_SOFT * ts, 0.7 * pix);	// half the shadow edge's ramp
		float bend = 0, bendPx = 0;
		if (SKY_BEND_SKY)
		{
			// the sky bent round the picture's hole near it, easing to the true hole's bending
			float3 dp;
			seen = lensDir(v, hole, xh, dp) && seen;
			bendPx = smoothstep(SKY_BEND_PX_LO, SKY_BEND_PX_HI, ts / (0.7071 * pix));
			bend = (1 - smoothstep(SKY_BEND_NEAR * ts, SKY_BEND_FAR * ts, th)) * bendPx;
			dd = normalize(lerp(dd, dp, bend));
		}
		// the sky looked up as wide as a pixel's bent footprint (taken here, before any pixel leaves: the lens squeezes
		// much of the sky into a pixel near the shadow, where single looks drew 1 px beads, round h7)
		float3 gx = ddx(dd) * lerp(1, SKY_BEND_BLUR, bend), gy = ddy(dd) * lerp(1, SKY_BEND_BLUR, bend);
		float skyRim = lerp(1, smoothstep(ts, SKY_BEND_RIM * ts, th), bendPx);	// no bright line on the shadow, round h7
		float lensDark = SKY_HOLE && th > ts ? 1 - SKY_LENS_DARK * exp(-(th - ts) * (th - ts) / (ts * ts)) : 1;
		float coverLine = 0;	// edge on, how much the line before the hole hides of the ring
		// (from half SKY_NEAR to twice it since 0.43.444: easing in from the hole itself, 22 ls from GRS 1915+105 the gas
		// kept 80 % of its light, white fog to the horizon with the bent light a pale ring lost in it, the owner's picture
		// of 2026-12-18)
		float deep = 1 - smoothstep(SKY_NEAR, 3.5 * SKY_NEAR, length(hole / rs) / disc.z);
		// the far side's light bent round the picture's hole (skyArch) takes the straight glow's place near the hole
		// (of a narrow disc its inner part only: all of HIP 63835's bent, 20 of the picture's r_s wide, a line ran across it
		// where the bent half met the straight one)
		float planeInv = 0;	// 1 / metres to the gas on the straight ray (holeWay)
		float2 archR = min(float2(SKY_ARCH_IN, SKY_ARCH_OUT), float2(0.2, 0.45) * ph.y);
		float archW = SKY_HOLE && SKY_ARCH > 0 ? (1 - smoothstep(0.7 * SKY_ARCH_FAR * ts, SKY_ARCH_FAR * ts, th)) * bendPx
			* smoothstep(0.6 * archR.y, 1.2 * archR.y, 1 / xh) : 0;	// none with the camera among that gas itself
		{
			// the glow along the straight ray: its near half stands before the hole (looked up along the bent ray,
			// round s2a, the lens's ring cut a gap some 10 px wide into the edge-on line at 35 ls)
			float open;
			bool ok;
			// within the gas layer (SKY_LAYER) the half of the sky away from the plane mirrored into it
			float3 O = -hole / rs;
			float on = dot(O, axis), vn = dot(v, axis);
			float rc = length(O - on * axis);
			float layerH = SKY_LAYER * SKY_FLOOR * max(rc, holeIn * disc.z);
			float inside = 1 - smoothstep(0.85, 1, rc / disc.z);
			float inLayer = (1 - smoothstep(0, layerH, abs(on))) * inside;
			// Within the rim the gas goes on past its horizon: the angle to the plane (down: towards it) eases off to 0
			// instead of crossing it, so above the horizon the ray stands for ever farther gas, out over the rim and into the
			// dark. Mirrored there (0.43.441) the disc's image came loose from its horizon as the ship rose: a second disc
			// in the sky (ed_frame74842, ed_frame76003). Only within the layer (SKY_LAYER) both halves are alike. And the
			// strip SKY_FLOOR wide was drawn from the point behind the camera: a band with two hard edges (ed_frame44074).
			float toPlane = on >= 0 ? -1 : 1, down = vn * toPlane;
			bool away = down < 0;
			float near = inside * (1 - smoothstep(0, SKY_NEAR_HIGH, abs(on) / disc.z));
			float w = 2 * SKY_FLOOR * near;
			float eased = lerp(0.5 * (down + sqrt(down * down + w * w)), abs(down), inLayer);
			float layer = away ? max(inLayer, near * exp(down / SKY_NEAR_RIM)) : 1;
			if (abs(vn) < SKY_FLOOR)
				layer = max(layer, 1 - near);
			float3 vp = inside > 0 ? normalize(v + (toPlane * eased - vn) * axis) : v;
			float3 p = skyPoint(O, vp, axis, disc.z, lerp(SKY_FLOOR, 0.0005, near), open, ok);
			if (ok && rsm > 0)
				// Never nearer than a quarter of the hole's distance (0.43.448). T is the difference of two places known
				// to a float's 24 bits: at 106 ls the hole's distance steps by 2 to 4 km, so a ship at 284 m/s gave T = 0
				// for many frames and then one step; gas on a ray that met the plane a few km off got ways of many
				// pixels in that frame (the owner, inside the disc: its contours "blinking in a rhythm" in 8 px blocks).
				// Beyond a quarter of the distance such a step is under a hundredth of a pixel.
				planeInv = min(1 / max(length(p - O) * rsm, 1), 4 * rs / rsm);
			open = max(open, SKY_FLOOR);
			if (ok && layer > 0)
			{
				float u = length(p) / (disc.z * edgeShape(p, axis));
				float f = skyCorona(u), nearSide = 0;
				if (SKY_HOLE)
				{
					// the gas's inner edge: face on a dark gap round the hole; edge on the gas before the hole along
					// the ray (at the inner edge's light) covers it. Behind the shadow the far side is hidden; the near
					// side lies over the shadow, its edge there feathered over SKY_HOLE_FEATHER of the shadow's radius
					// on the sky (a plane point d before or behind the hole stands d open from it on the sky; round h1:
					// a hard chord, "a black dome")
					float faceOn = smoothstep(0.05, 0.2, open);
					// (the gap's edge feathered over the same width on the sky: slanted, a sharp edge in the plane drew
					// "a thin dark lid" over the shadow, round h1)
					float soft = clamp(SKY_HOLE_FEATHER * LENS_B_CRIT / ph.y / max(open, 0.05), 0.15 * holeIn, 0.6 * holeIn);
					// Behind the shadow the far side is hidden, the gas along the ray (fill) too once the disc is seen
					// slanted (round h3: in arrival, at 0.1 open, the fill lit the shadow's far half, "a glass marble");
					// edge on it is the gas before the hole and the line keeps its width over the shadow.
					float a = SKY_HOLE_FEATHER * LENS_B_CRIT * disc.z / ph.y / max(open, 0.05);
					float hide = (1 - smoothstep(ts - hs, ts + hs, th)) * smoothstep(-a, a, dot(p, vp));
					float fill = skyCorona(max(u, holeIn));
					// (seen from within the disc never the gas along the ray: the rays over the shadow's upper half graze the
					// far side there, and that half stood grey with a straight step across the hole, 0.43.443)
					f = lerp(fill * (1 - hide * max(smoothstep(0.03, 0.07, open), inside)), f * smoothstep(holeIn - soft, holeIn + 0.5 * soft, u) * (1 - hide), faceOn);
					// the horizon's soft edge is the gas's light, not a mirror of the gap round the hole
					if (away)
						f = lerp(fill, f, inLayer / max(layer, 1e-4));
					// what hides the ring: edge on the line before the hole, the disc's body only (round h17: hidden also by
					// the near side's gas seen slanted, as since round h1g, the far side's arch over the shadow was "a dim,
					// lumpy hump" and "the ring switches off" as the view tilts; drawn, "the clearest Gargantua read")
					float front = 1 - smoothstep(-a, a, dot(p, vp));
					coverLine = (1 - smoothstep(0.85, 1.15, u)) * (1 - faceOn) * saturate(2.5 * fill / skyCorona(holeIn)) * front;
					nearSide = front;
				}
				// the gas turning (SKY_SWIRL_TURN, above), none where the shadow is under some 3 px across (its lumps 1 to 2 px)
				float3 a1 = normalize(cross(axis, abs(axis.y) < 0.9 ? float3(0, 1, 0) : float3(1, 0, 0)));
				float az = atan2(dot(p, cross(axis, a1)), dot(p, a1));
				float sw = skySwirl(u, az, iniRow(553).w) * lerp(SKY_SWIRL_INNER, 1, smoothstep(0.2, 0.35, u))
					* (1 - smoothstep(SKY_SWIRL_OUT, SKY_SWIRL_OUT + 0.25, u)) * smoothstep(1.5, 3, ts / (0.7071 * pix));
				// where the stream lands (STREAM_LAND): a glow trailing downstream round the rim, the stream's lumps carried
				// on through it, as faint as the gas's own where the hole's shadow is under some 3 px across
				float land = 0;
				if (STREAM_LAND > 0 && dot(gEdgeDir, gEdgeDir) > 0.5)
				{
					float da = atan2(dot(p, cross(axis, gEdgeDir)), dot(p, gEdgeDir)) - iniRow(569).w;
					da -= 6.2831853 * round(da / 6.2831853);
					float du = (u - STREAM_LAND_U) / STREAM_LAND_W, dt = da / (da > 0 ? STREAM_LAND_TRAIL : STREAM_LAND_HEAD);
					float2 q0, q1, q2;
					streamCurve(disc.z, q0, q1, q2);
					float n = streamLumps(1, da, q0, q1, q2, iniRow(570).w, iniRow(553).w) * smoothstep(1.5, 3, ts / (0.7071 * pix));
					land = STREAM_LAND * exp(-0.5 * (du * du + dt * dt) + STREAM_LAND_LUMPS * STREAM_FLOW * n);
				}
				light = (face > 0 ? col : gasColour(u, disc.y, disc.z)) * level * layer * f * (1 + land) * pow(open, -SKY_SLANT) * lerp(lensDark, 1, nearSide)	// the near side's gas before the lens
					* exp(sw * (sw > 0 ? SKY_SWIRL_LUMP : SKY_SWIRL_LANE));
				// (the gas next to the hole keeps the ring's share, as its far side's bent light does: the inner disc a bright
				// oval round the hole, its far side arched over it)
				// Before the hole's shadow, seen from within half the disc's radius, the gas is thinned as deep in the disc
				// and to SKY_NEAR_HOLE of that (the hole stays black: 8 % of the unthinned glow, far over white, was grey,
				// the owner's picture of 2026-12-18); the inner gas's bright band crosses it at SKY_BAND_HOLE, seen
				// near edge on only (to 0.15 open; from 10 degrees up it lay over half the shadow, a grey lid).
				float inSh = SKY_HOLE ? (1 - smoothstep(ts - hs, ts + hs, th)) * (1 - smoothstep(0.5, 0.9, length(O) / disc.z)) : 0;
				float share = archW * skyNearShare(u * ph.y, archR);
				light *= lerp(1, lerp(SKY_NEAR_LIGHT, SKY_NEAR_RING, share), max(deep, inSh));
				// in the layer's middle the shadow seen through SKY_LAYER_HOLE of the gas's light from both halves of the
				// sky (SKY_LAYER, above)
				if (SKY_HOLE)
					light *= (1 - inSh * (1 - lerp(SKY_NEAR_HOLE, SKY_BAND_HOLE, share * (1 - smoothstep(0.04, 0.15, abs(on) / length(O)))))) * lerp(1, away ? SKY_LAYER_HOLE : 1 - (1 - SKY_LAYER_HOLE) * inLayer, 1 - smoothstep(ts - hs, ts + hs, th));
			}
			if (archW > 0)
			{
				// edge on the plane tilted to be at least SKY_FLOOR open to the camera, as skyPoint's
				float3 cam = -hole;
				float cn = dot(cam, axis);
				float3 ax = axis;
				if (abs(cn) < SKY_FLOOR)
					ax = normalize(axis - cn * cam) * sqrt(1 - SKY_FLOOR * SKY_FLOOR) + cam * (cn < 0 ? -SKY_FLOOR : SKY_FLOOR);
				float um;
				float4 arch = skyArch(v, hole, xh, ax, ph.y, archR, 1 - smoothstep(0, 3 * SKY_FLOOR, abs(cn)), um);
				// near the hole as bright as the ring (deep in the disc the glow is thinned, SKY_NEAR_LIGHT), farther out as the
				// straight glow it takes over from
				// It takes the straight glow's place where it is brighter, by a smooth max as the ring's below (the far side's
				// straight glow taken out behind the hole and the bent light added, dark notches with straight edges stood
				// beside the hole where the one ended before the other began: ed_frame27210)
				float3 ac = (face > 0 ? col : gasColour(um, disc.y, disc.z)) * level * SKY_ARCH * archW * smoothstep(ts - hs, ts + hs, th);
				float2 deepen = lerp(1, float2(SKY_NEAR_LIGHT, SKY_NEAR_RING), deep);
				float3 al = ac * dot(arch.xy, deepen);
				float3 am = max(light, al), ak = max(0.5 * am - abs(light - al), 0);
				light = am + ak * ak / max(2 * am, 1e-30);
				light += ac * dot(arch.zw, deepen);	// the second image: light of its own, added
			}
			if (SKY_HOLE)
			{
				// the ring of light that circled the hole: from the shadow's soft edge fading outwards; edge on brighter above
				// and below the hole than at its sides (SKY_RING_SIDE; round h2: brighter over the far side only it read as
				// "a dark ball lit from below"; round h3: at 1.5 px "a hairline"); as bright seen slanted as face on, the far
				// side's light bent round and seen near face on (round h15: slanted as the glow, "a neon O-ring round a black
				// ball"); it takes the place of the glow where it is brighter, by a smooth max (added, it drew knots on the
				// edge-on line, round h1; a plain max drew a crease where the ring's tail met the glow); edge on the line
				// before the hole hides it
				float w = max(SKY_RING_W * ts, 3 * pix);
				float ring = smoothstep(ts - hs, ts + hs, th) * exp(-max(th - ts, 0) / w);
				float3 ap = axis - hole * dot(axis, hole), eo = v - hole * dot(v, hole);	// the axis on the sky, the pixel from the hole
				float cps = dot(eo, ap) * rsqrt(max(dot(eo, eo), 1e-20));
				float side = 1 - (1 - SKY_RING_SIDE) * saturate(dot(ap, ap) - cps * cps);
				float3 rl = (face > 0 ? col : gasColour(holeIn, disc.y, disc.z)) * level * SKY_RING * lerp(1, SKY_NEAR_RING, deep) * skyCorona(holeIn) * ring * side * (1 - coverLine);
				float3 mx = max(light, rl), hk = max(0.5 * mx - abs(light - rl), 0);
				light = mx + hk * hk / max(2 * mx, 1e-30);
			}
		}
		// the stream: light only, as the star's light it scatters (its depth times the star's dilution and Thomson's
		// phase, the free-free light some half again), easing off past SKY_STREAM_CAP
		float xs = 1.5 * skyTau * skyLit;
		xs = STREAM_PIVOT * pow(max(xs, 0) / STREAM_PIVOT, STREAM_GAMMA);	// (STREAM_GAMMA, above)
		float3 st = starSurf * (SKY_EXPOSURE / DISC_LOOK_EXPOSURE) * (face > 0 ? faceSky / face : 1) * xs / (1 + xs / SKY_STREAM_CAP);
		if (!seen || inHole)
		{
			// The shadow hides what lies behind the hole: with its distance edcas_disc_over.hlsl puts it back over
			// Elite's star sprites and hides the bodies behind it (2026-12-13, the owner: "the black hole disappears
			// when the star is behind it", and from 1000 ls it "sometimes blinks white": a sky star's image, which
			// the true lens brightens up to 100 times inside the picture's shadow, drawn over it)
			o0.xyz = light + st;
			o1 = float4(o0.xyz, holeLs);
			o2 = float4(holeWay(v, vgx, vgy, holeT, rs / max(rsm, 1e-30)), 0, 0);
			return;
		}
		float3 c;
		if (SKY_BEND_SKY && bend > 0)
		{
			// smeared along the ring round the hole (SKY_BEND_SMEAR)
			float3 tg = cross(hole, v);
			float tl = length(tg);
			tg = tl > 1e-6 ? tg / tl : 0;
			c = 0;
			[unroll] for (int k = -2; k <= 2; k++)
			{
				float3 w = normalize(v + tg * (k * SKY_BEND_SMEAR * pix));
				float3 dt, dq;
				lensDir(w, hole, rs, dt);
				lensDir(w, hole, xh, dq);
				float tw = acos(clamp(dot(w, hole), -1, 1));
				float bk = (1 - smoothstep(SKY_BEND_NEAR * ts, SKY_BEND_FAR * ts, tw)) * bendPx;
				c += skyCubeGrad(normalize(lerp(dt, dq, bk)), gx, gy);
			}
			c *= skyRim / 5;
		}
		else
			c = SKY_BEND_SKY ? skyCubeGrad(dd, gx, gy) * skyRim : skyCube(dd);
		float3 cs = exp2(log2(c) * cb2[16].x) * cb2[15].xyz * cb2[15].w;
		o0.xyz = tone(c, cs, v1) * cb2[16].y * lensDark + light + st;
		o1 = float4(o0.xyz, 0);
		// the ring, the bent light and the bent sky stand at the hole's distance (to 4 of the shadow's radii, easing to
		// the gas's own on the straight ray by 8)
		o2 = float4(holeWay(v, vgx, vgy, holeT, lerp(planeInv, rs / max(rsm, 1e-30), SKY_HOLE ? 1 - smoothstep(4 * ts, 8 * ts, th) : 0)), 0, 0);
		return;
	}
	// the picture's scale: k real r_s to one of the picture's
	bool show = fed && DISC_PICTURE && rsm > 0;
	float k = show ? disc.z / DISC_SHOW_OUTER : 1;
	float xd = show ? min(rs * k, 0.5) : rs;
	bool shadow = false;
	if (show && disc.x > 0.5 && rs > 0)
	{
		// into the picture's hole: under the critical impact parameter sqrt(27) / 2 and inwards
		float ct = dot(v, hole);
		shadow = ct > 0 && sqrt(saturate(1 - ct * ct)) / (xd * sqrt(1 - xd)) < 2.598;
	}
	bool onDisc = disc.x > 0.5 && rs > 0 && discHit(v, hole, xd, axis, show ? DISC_SHOW_OUTER : disc.z, aspect, hit);
	// the thin sheet's body: its optical depth along the ray (rows the rim edge on), and a hit where the ray crosses
	// the body but no sheet within the outer radius
	float bodyTau = 0;
	bool bodySurf = false;
	bool atm = false;	// the atmosphere's surface seen along the ray (its point and normal light the gas)
	float3 atmP = 0, atmN = axis;
	if (fed && !show && aspect <= 0 && disc.x > 0.5 && rs > 0 && iniRow(562).w > 0)
	{
		float tph;
		float3 pph, nph;
		bodyTau = bodyMarch(-hole / rs, v, axis, discAspect(), disc.z, tph, pph, nph);
		if (bodyTau > 1e-3)
		{
			atm = true;
			atmP = pph;
			atmN = nph;
			float zp = dot(pph, axis);
			float Rp = sqrt(max(dot(pph, pph) - zp * zp, 0));
			// the atmosphere's own surface where no sheet is on the ray (above and below the sheet's edge, edge on)
			// and out at the rim, where it hides the sheet's crossing (the sheet keeps the middle: its light bends)
			if (!onDisc || (Rp > 0.85 * disc.z && tph < hit.far))
			{
				float far0 = onDisc ? hit.far : tph;
				onDisc = true;
				hit.R = max(Rp, 0.05 * disc.z); hit.g = 1; hit.mu = abs(dot(v, axis)); hit.alpha = 1; hit.az = 0; hit.irr = 0;
				hit.far = min(far0, tph); hit.pos = pph; hit.normal = nph;
				bodySurf = true;
			}
		}
	}
	// the corona in front of the disc (or all of it where no disc is on the ray), lit by the star as seen from the
	// hole (its source function J = W I*, the dilution factor W there); the part behind the disc shows through the
	// disc's thin gas (round g6d: cut off at the atmosphere's faint edge it was a dark band along it)
	float3 coronaBack = 0;
	float throughBack = 1;
	if (DISC_CORONA_TAU > 0 && fed && !show && disc.x > 0.5 && rs > 0 && dot(star, star) > 0.5 && iniRow(574).w > 0)
	{
		float sh = saturate(iniRow(574).w / gSep);
		float3 src = starSurf * 0.5 * (1 - sqrt(1 - sh * sh)) * thomson(dot(star, v), sqrt(1 - sh * sh));
		float ct = coronaTau(-hole / rs, v, axis, disc.z, 0, onDisc ? hit.far : 1e9);
		glow = src * (1 - exp(-ct));
		through = exp(-ct);
		if (onDisc)
		{
			float cb = coronaTau(-hole / rs, v, axis, disc.z, hit.far, 1e9);
			coronaBack = src * (1 - exp(-cb));
			throughBack = exp(-cb);
		}
	}
	if (onDisc)
	{
		shadow = false;
		hit.far *= k;
		float R = max(hit.R, 3);
		float T = disc.y * pow(R, -0.75) * pow(saturate(1 - sqrt(3 / R)), 0.25);
		float limb = 1, mean = T;
		// The companion heats the sheet (the released disc had only the gas's own heat, and stood orange beside a
		// blue star): the star is a ball of radius R* whose centre lies in the disc's plane, so half of it stands
		// over the sheet's horizon. A flat surface gets from such a ball, s = R* / d,
		//   F = sigma T*^4 (asin(s) - s sqrt(1 - s^2)) / pi
		// (the half ball's view factor), and gives it off again: T^4 adds. A cool, far companion changes nothing
		// (HIP 34707 B keeps its gold); HIP 63835 A (84 281 K, s 0.5 to 0.8) heats the whole sheet to some
		// 40 000 K, blue-white.
		float Rstar = iniRow(574).w;
		float Tstar = 0;	// the star's heating alone (round g27: the soft core)
		// ... and the inner disc's X-rays heat it (Dubus et al. 1999, the client's T_i, w561): T_i R^(-1/2), which
		// passes the star's heating at HIP 63835 B inside a tenth of the radius: the brighter middle.
		if (fed && aspect <= 0)
		{
			float Ti = iniRow(561).w * rsqrt(R);
			T = sqrt(sqrt(T * T * T * T + Ti * Ti * Ti * Ti));
			mean = T;
		}
		if (fed && Rstar > 0 && dot(star, star) > 0.5)
		{
			// at the atmosphere's surface seen along the ray, turned as its normal is (round g6): where it turns to
			// the star (the rim's wall) all of the star's face lights it, some 75 000 K at HIP 63835 B
			float3 hp = atm ? atmP : hit.pos;
			float3 ts = star * gSep - hp;
			float dw = length(ts);
			float sd = saturate(Rstar / dw);
			// The whole sheet heated as a flat surface (round g29b, the Elite and looks raters of g27b: the rim's wall
			// that faces the star, up to 7 times the face's light by the atmosphere's normal, drew a bright stripe along
			// the band edge on and a ridge round the far rim: "the lit edge of a solid plate").
			float Tc = iniRow(573).w * sqrt(sqrt(ballView(0, sd)));
			T = sqrt(sqrt(T * T * T * T + Tc * Tc * Tc * Tc));
			mean = T;
			Tstar = Tc;
		}
		if (aspect > 0)
		{
			// the inner disc's X-rays heat the outer disc's surface (T^4 adds), the turbulence varies it, and a
			// grey atmosphere is darker towards its limb (Eddington: (2 + 3 mu) / 4 of the mean)
			float Ti = iniRow(561).w * rsqrt(R) * sqrt(sqrt(hit.irr));
			T = sqrt(sqrt(T * T * T * T + Ti * Ti * Ti * Ti));
			// The companion heats the gas that faces it: what its light brings, sigma T*^4 (R* / d)^2 times the
			// cosine, is given off again (T^4 adds). The star is no point: seen from the disc it is a ball of the
			// angular radius asin(R* / d), which still lights a surface it stands edge on to (the cosine eased by
			// that sine). A hot star outshines the disc's own X-rays there by far: HIP 63835 A (84 281 K, 0.62 of
			// the distance wide) heats the rim's near side to some 60 000 K, where the far side keeps its 4400 K.
			// Not done: the disc's own shadow on itself.
			float Rstar = iniRow(574).w;
			if (Rstar > 0 && hit.irr >= 0)
			{
				float3 toStar = star * gSep - hit.pos;
				float d = length(toStar);
				float wide = saturate(Rstar / d);
				float facing = saturate((dot(hit.normal, toStar / d) + wide) / (1 + wide));
				float Tc = iniRow(573).w * sqrt(wide) * sqrt(sqrt(facing));
				T = sqrt(sqrt(T * T * T * T + Tc * Tc * Tc * Tc));
			}
			mean = T;
			if (hit.alpha > 0.5)
				far = hit.far * rsm / 299792458.0;
			if (rsm > 0)
				T *= exp(DISC_TURB * discTurbulence(R, hit.az, 299792458.0 / rsm * sqrt(0.5 / (R * R * R)), iniRow(553).w));
			limb = (2 + 3 * hit.mu) / 4;
		}
		float3 light = blackbody(hit.g * T) * DISC_SUN_SURFACE * limb;
		// Elite shows a star's surface far dimmer than its temperature asks: an F8 star of 6228 K at 0.437 of the
		// scene's scale (ed_frame311038), HIP 63835 A, an O star of 84 281 K, at 1.53 (ed_frame66805), as T^0.48
		// where a blackbody's luminance goes as T^4 falling to T. A fed disc spans 4000 K to millions: drawn at
		// its true radiance all but its rim is past the picture's white. So the gas at each radius has the
		// brightness Elite gives a star of its temperature there, and what changes it there (the Doppler shift,
		// the turbulence, the limb darkening) changes it by its true factor.
		// The thin sheet: the gas hotter than 6228 K the same way (cooler gas keeps its true radiance, as released:
		// the gold rim and the white middle of a disc round a cool companion are unchanged but for the hottest
		// middle, which was past white already).
		float onStars = 0.437 * pow(mean / 6228, 0.48) / (DISC_SUN_SURFACE * max(dot(blackbody(mean), float3(0.2125, 0.7154, 0.0721)), 1e-30));
		if (aspect > 0)
			light *= onStars;
		else if (fed)
		{
			// A sheet the companion heats past white (T0 > 6228 K): its true radiance relative to the star-lit face
			// at the hole's place, which is shown at its true ratio to the star as drawn (face, above). The ratios are the gas's own: the half facing the star some 1.6 times the far half (51 000
			// against 35 000 K at HIP 63835 B), the X-ray heated middle brighter still, its innermost part past
			// white. A disc round a cool companion keeps the released brightness (never above its true radiance:
			// the two meet near 6100 K).
			if (T0 > 6228 && face > 0)
			{
				// the look (round g27): the soft core, the falloff to the rim, the band's height edge on
				// the falloff by the radius of the gas seen (the sheet's crossing of a ray in its plane lies anywhere:
				// round g27 drew a bright line along the band's middle by it)
				// and the inner disc's heat at the seen gas's radius too (round g29: at the sheet's crossing it drew a
				// stripe along the band's lower third, where rays aimed just under the middle cross the plane near the hole)
				float3 hq = atm ? lookPoint(-hole / rs, v, axis) : hit.pos;
				float Rq = length(hq - axis * dot(hq, axis));
				float Rx = max(Rq, 3);
				float Tv = disc.y * pow(Rx, -0.75) * pow(saturate(1 - sqrt(3 / Rx)), 0.25);
				float Tx = iniRow(561).w * rsqrt(Rx);
				float Tin = sqrt(sqrt(Tv * Tv * Tv * Tv + Tx * Tx * Tx * Tx + Tstar * Tstar * Tstar * Tstar));
				float Tl = Tstar > 0 ? Tstar * (1 + DISC_LOOK_CORE * (1 - exp(-max(Tin / Tstar - 1, 0) / DISC_LOOK_CORE))) : T;
				light = drawn(blackbody(hit.g * Tl)) * limb * (face / max(dot(blackbody(T0), float3(0.2125, 0.7154, 0.0721)), 1e-30))
					* discLook(Rq / (disc.z * edgeShape(hq, axis)));
			}
			else
				light *= min(onStars, 1);
			// the thinning rim
			float ur = R / (disc.z * edgeShape(hit.pos, axis));
			// the atmosphere's integral wherever it was taken (it holds the sheet's column; the sheet's own law at a
			// grazing ray drew a dark seam round the band's end, round g6d); the sheet's law in the middle, where
			// light bends and the straight rays of the integral are not exact
			float sheetTau = DISC_RIM * rimColumn(ur) / max(hit.mu, 0.05);
			hit.alpha = 1 - exp(-(atm ? (R < 0.1 * disc.z ? max(sheetTau, bodyTau) : bodyTau) : sheetTau));
			// edcas_disc_over.hlsl puts the disc among Elite's bodies opaque: only where it is opaque
			if (hit.alpha > 0.9 && rsm > 0)
				far = hit.far * rsm / 299792458.0;
		}
		if (show)
		{
			float omega = 6.2831853 / DISC_SHOW_TURN * pow(R / 3, -1.5);
			// a pixel is some 7e-4 rad: its size on the sheet over the radius
			float foot = hit.far / k * 7e-4 / (max(hit.mu, 0.05) * R);
			float band = discStreaks(R, hit.az, omega, iniRow(553).w, foot);
			float lr = log(R / 3), lo = log(DISC_SHOW_OUTER / 3);
			float u = saturate(lr / lo);	// 0 at the inner edge, 1 at the rim
			// broad rings, lighter and darker, that do not turn
			float wide = 0.5 + 0.5 * (0.6 * discNoise(float2(lr * 2.3 + 7, 0.5), 1) + 0.4 * discNoise(float2(lr * 6.1 + 3, 0.5), 1));
			// the outer part thins out into streaks and clumps with the sky between them
			float clump = 0.5 + 0.5 * discNoise(float2(lr * 2.1 + 3, (hit.az - omega * iniRow(553).w) * (5 / 6.2831853)), 5);
			float Tshow = min(DISC_SHOW_T * exp(DISC_SHOW_FALL * (lo - lr) * 3.2), 7500);
			float3 bb = blackbody(hit.g * Tshow);
			// the beaming: a blackbody's luminance goes with the shift as its colour does, times the shift's cube
			// for the gas's motion (the table is per temperature; g^3 of the intensity's g^4 is left to add)
			float g3 = hit.g * sqrt(hit.g);	// the look: half the true power, or the far side is lost in the dark
			float streak = 0.12 + 0.88 * band * band * (3 - 2 * band);
			light = bb / max(dot(blackbody(Tshow), float3(0.2125, 0.7154, 0.0721)), 1e-30)
				* DISC_SHOW_RIM * exp(1.5 * (lo - lr)) * g3 * streak * (0.55 + 0.9 * wide * wide) * (0.7 + 0.6 * clump)
				* saturate((R - 3) * 1.5);
			// the outer part thins out into streaks and clumps with the sky between them
			float edge = saturate((1 - u) / 0.45);
			hit.alpha = saturate(edge * edge * (0.2 + 2.2 * band * clump) * 1.6 + saturate(edge * 2.5 - 1.6));
			far = hit.alpha > 0.5 ? hit.far * rsm / 299792458.0 : 0;
		}
		// A thin disc (kind 1, fed by a companion) is opaque: it hides what lies behind it, but for its thin outer
		// edge. Sagittarius A*'s flow (kind 3) is hot,
		// thick and optically thin: its light is added to whatever lies behind it, the lensed sky or the shadow, and
		// it hides nothing. A blackbody at its temperature is the most it can give (an optically thin gas emits less
		// than a blackbody at its temperature): an upper bound.
		if (disc.w < 2.5)
		{
			// behind the wind (glow, through)
			// the stream before the disc: over the disc's light and over what the disc lets through. Where the stream
			// runs into the disc's gas the two lie at one depth: the part before the disc eases in over the stream's
			// width (a hard before-or-behind drew a dark line round the band's end where it flipped, round g7)
			float sAf = streamAlpha * saturate(0.5 + (hit.far - streamFar) / (2 * iniRow(570).w));
			if (sAf > 0.002)
			{
				glow += through * (streamLight * sAf + (1 - sAf) * light * hit.alpha);
				through *= (1 - sAf) * (1 - hit.alpha);
				streamAlpha = 1 - (1 - streamAlpha) / max(1 - sAf, 1e-3);	// the rest of it behind the disc
			}
			else if (hit.alpha > 0.995)
			{
				o0.xyz = glow + through * light;
				o1 = float4(o0.xyz, far);
				return;
			}
			else
			{
				glow += through * light * hit.alpha;
				through *= 1 - hit.alpha;
			}
		}
		else
			glow += through * light;
	}
	// the corona behind the disc's thin gas
	glow += through * coronaBack;
	through *= throughBack;
	// the stream behind the disc's thin edge, or with no disc on the ray
	glow += through * streamAlpha * streamLight;
	through *= 1 - streamAlpha;
	// The stream stays behind Elite's bodies (no distance for edcas_disc_over.hlsl): that pass draws opaque, and
	// the translucent stream drawn so over the star was a pale box on its face (round g2).
	o0.xyz = glow;
	o1 = float4(glow, far);
	if (shadow)
	{
		// the picture's shadow hides the sky and what lies behind the hole
		o1.w = far > 0 ? far : rsm / rs / 299792458.0;
		return;
	}
	if (!lensDir(v, hole, rs, dir))
		return;	// the shadow: nothing comes out of it (but a thin flow in front of it)
	float3 c = skyCube(dir);
	float3 col = exp2(log2(c) * cb2[16].x) * cb2[15].xyz * cb2[15].w;
	o0.xyz = tone(c, col, v1) * cb2[16].y * through + glow;
	o1 = float4(o0.xyz, far);
}
