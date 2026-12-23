// Cuppy in the ship's HUD (client 0.43.481, the owner 2026-12-22: "like the compass next to the scanner", on the
// scanner's other side, in the compass's colour). edcas.ini runs this at each paste of Elite's gauge panel
// (README-ELITE.md "The HUD": the panel shaders paste pieces of a flat texture onto the cockpit), with Elite's own
// vertex shader and its constants (`draw = from_caller`), and writes into the five texels of Anchor what Cuppy's
// shader needs to stand there in this frame: no picture is drawn.
//
// The gauge panel is the texture 1.2 to 1.3 times as wide as high (1466 x 1200 at 3440 x 1440; EDHM and hud.py tell
// it the same way). In it (measured in ed_frame141447, ed-captures/hud/cuppy-in-hud/README.md):
// - the compass: the square 246 to 327 x 140 to 225 around (286.5, 182.5), its ring 36 texels from the middle (35 to 37.5 well covered);
// - Cuppy's place: (402, 42) in the plane of the speed number's piece (the speed number around (300, 105)). That piece
//   is a bent strip of columns 16 texels wide, two triangles each, each in a plane of its own: carried from the
//   triangle 288.5 to 304.9 x 72.7 to 137.1 (its upper right half), the one the spot was measured in. Its
//   neighbours put Cuppy 2 to 6 pixels aside (ed_frame33742). So only the pixels within 2 texels of (299, 95), 5
//   texels inside that triangle, write it. On the
//   screen that is the compass mirrored about the scanner's middle: the compass sits beside the heat number, Cuppy
//   beside the speed number.
// A pixel knows its place in the texture (TEXCOORD8) and, by the derivatives, how the texture lies on the screen
// around it; so each pixel near a reference texel can say exactly where any other texel of its piece lands.
// Exactly, since 0.43.482: the screen place times the depth (x w, y w, w; SV_Position.w is the depth w) is a straight
// function of the texture place on a flat piece, so its derivatives carry it to any texel without error, and every
// pixel near a reference texel writes the same answer. Before, the screen place itself was carried along a straight
// line: off by up to 6 pixels over the 100 texels to Cuppy's spot, a different amount from each pixel, and which
// pixel's answer was kept changed from frame to frame: Cuppy shook while the ship lay still (the owner, captures
// 33742 to 33744).
// Temporal Anti-Aliasing's shift of the camera (row 691) is not taken off: EDCAS's DLL shifts nothing from the first
// HUD draw on (TAA-FIXES.md), so the pastes lie where the picture shows them.
//
// Since 0.43.483 the compass is not used at all (the owner, 2026-12-22): when a target is marked the compass blinks,
// and Cuppy blinked with it (its colour was read from the ring's texels, its size and tilt from the compass's corners);
// and looking aside puts the compass at the picture's edge, where the wide view stretches it, and Cuppy grew with it.
// Now all of it comes from the speed number's piece at Cuppy's own place: the middle, the size (the square of the
// compass's 81 x 85 texels carried to Cuppy's texel in that plane, which is twisted, so only its area is used), and the
// colour is Elite's orange through the player's colour matrix (what Elite does to the ring's texel, without the texel).
//
// Anchor (RWTexture2D 5 x 1, cleared by edcas.ini after Cuppy's draw):
//   0: the square of the compass's size at Cuppy's place: its axes across (x y) and down (z w), 0 to 1 across and down
//      the picture; only its area counts (edcas_cuppy.hlsl stands Cuppy upright in a square of that area)
//   1: unused
//   2: Cuppy's middle on the screen, in the same fractions (x y), z 1 once written
// Fractions of the picture, not pixels: Elite pastes the HUD into its scene at the render size (0.67 of the screen in
// the test game, its supersampling setting), and Cuppy is drawn on the screen. cb1[331].zw is one over the render
// size (hud.py SCREEN).
//   3: the compass ring's colour as Elite makes it: its texel (255, 123, 18) to the power 1.6 through the player's
//      colour matrix cb1[85..87] (EDCAS's own HUD colours are put on in edcas_cuppy.hlsl, at Cuppy's place), w 1
Texture2D<float4> T1 : register(t1);
Texture2D<float4> T2 : register(t2);
RWTexture2D<float4> Anchor : register(u7);
cbuffer Elite : register(b1)
{
	float4 cb1[332];
};

static const float2 COMPASS = float2(286.5, 182.5);
static const float2 COMPASS_HALF = float2(40.5, 42.5);
// The compass ring's texel in the panel, Elite's orange before the player's colour matrix.
static const float3 RING_TEXEL = float3(255, 123, 18) / 255;
// The triangle of the speed number's column that Cuppy's place was measured in (its upper right half): any pixel of it
// carries the place exactly, the more of them the longer it holds at the picture's edge.
static const float2 NUMBER_A = float2(288.5, 72.7), NUMBER_B = float2(304.2, 72.7), NUMBER_C = float2(304.9, 137.1);
static const float2 CUPPY = float2(402, 42);
// the texels of the measurement: the panel's size at 3440 x 1440; another size scales them
static const float2 PANEL = float2(1466, 1200);

bool is_panel(uint w, uint h)
{
	return w >= 256 && h > 0 && w >= 1.2 * h && w <= 1.3 * h;
}

// Where the texel `want` (in the measurement's texels) lands on the screen, as a fraction of the picture, from this
// pixel's place `here`. `at` is the pixel's place times the depth (x w, y w, w), `d_x` and `d_y` its derivatives,
// `dx` and `dy` those of `here`.
float2 land(float2 want, float2 here, float3 at, float3 d_x, float3 d_y, float2 dx, float2 dy)
{
	float2x2 m = float2x2(dx.x, dy.x, dx.y, dy.y);  // texels per screen pixel: columns d/dx, d/dy
	float det = m._11 * m._22 - m._12 * m._21;
	float2x2 inv = float2x2(m._22, -m._12, -m._21, m._11) / det;
	float2 k = mul(inv, want - here);   // the steps across and down that lead there, at this pixel's rate
	float3 there = at + k.x * d_x + k.y * d_y;
	return there.xy / there.z;
}

void main(float4 v0 : TEXCOORD0, float3 v1 : TEXCOORD4, float3 v2 : TEXCOORD6, float3 v3 : TEXCOORD7, float2 uv : TEXCOORD8,
	float4 position : SV_Position)
{
	uint w1, h1, w2, h2;
	T1.GetDimensions(w1, h1);
	T2.GetDimensions(w2, h2);
	// the panel is t2 in the shader with the shadow maps (3e934d97cbcd7307), t1 in the others
	bool second = is_panel(w2, h2);
	if (!second && !is_panel(w1, h1))
		return;
	float2 here = uv * PANEL;            // in the measurement's texels
	float2 dx = ddx(here), dy = ddy(here);
	if (abs(dx.x * dy.y - dx.y * dy.x) < 1e-8)
		return;
	float2 per_pixel = cb1[331].zw;  // one over the render size
	if (any(per_pixel <= 0) || any(per_pixel > 0.01) || position.w <= 0)
		return;
	float3 at = float3(position.xy * per_pixel * position.w, position.w);
	float3 d_x = ddx(at), d_y = ddy(at);
	// inside that triangle, half a texel in from its edges (the corners are measured to a tenth)
	float right_of_ac = here.x - (NUMBER_A.x + (here.y - NUMBER_A.y) * (NUMBER_C.x - NUMBER_A.x) / (NUMBER_C.y - NUMBER_A.y));
	float left_of_bc = NUMBER_B.x + (here.y - NUMBER_B.y) * (NUMBER_C.x - NUMBER_B.x) / (NUMBER_C.y - NUMBER_B.y) - here.x;
	if (here.y > NUMBER_A.y + 0.5 && right_of_ac > 0.5 && left_of_bc > 0.5) {
		float2 tl = land(CUPPY - COMPASS_HALF, here, at, d_x, d_y, dx, dy);
		float2 tr = land(CUPPY + float2(COMPASS_HALF.x, -COMPASS_HALF.y), here, at, d_x, d_y, dx, dy);
		float2 bl = land(CUPPY + float2(-COMPASS_HALF.x, COMPASS_HALF.y), here, at, d_x, d_y, dx, dy);
		float2 br = land(CUPPY + COMPASS_HALF, here, at, d_x, d_y, dx, dy);
		Anchor[uint2(0, 0)] = float4(0.5 * ((tr - tl) + (br - bl)), 0.5 * ((bl - tl) + (br - tr)));
		Anchor[uint2(2, 0)] = float4(land(CUPPY, here, at, d_x, d_y, dx, dy), 1, 0);
		float3 c = pow(RING_TEXEL, 1.6);
		c = c.x * cb1[85].xyz + c.y * cb1[86].xyz + c.z * cb1[87].xyz;
		c /= max(max(c.r, max(c.g, c.b)), 1e-4);
		Anchor[uint2(3, 0)] = float4(c, 1);
	}
}
