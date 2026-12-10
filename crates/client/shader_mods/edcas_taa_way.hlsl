// EDCAS's temporal anti-aliasing (client 0.43.365, README.md "Temporal anti-aliasing"): the cockpit's way back, from the
// ship's record of this frame and of the frame before (edcas_taa_ship*.hlsl). Writes ResourceEdcasTaaShipWay, 5 x 1:
// texels 0 to 3 the rows of a 4 x 4 that takes a pixel's (x, y, depth, 1) in this frame (as the filter's rows 695 to 698
// do for the world) to where the cockpit's point at it was in the frame before; texel 4 x 1 when the way holds, else 0.
// The game draws a cockpit vertex p at clip = VP (s R p + place - camera). The camera's place cancels in place -
// camera, so a shift of the world's origin between the frames changes nothing here. The way back:
//   clip before = VP' T(rel') (s'/s R' R^T) T(-rel) VP^-1 clip now      (rel = place - camera, ' = the frame before)
// Exact to 0.03 px (median) against the cockpit's vertices in captures 45207 to 45209.
// It does not hold, and the filter falls back to 0.43.363's near zone, when: a frame had no ship's record (no cockpit
// drawn: on foot, outside camera, menus, the first frame after a change), two draws named different records or views
// (Lo and Hi differ), the scale changed, a turn is not of unit length, or the camera moved more than RESEAT inside the
// ship between the frames (another seat, another ship).
Texture2D<float4> NowLo : register(t110);
Texture2D<float4> NowHi : register(t111);
// 0.43.370: t114 and t115 (they were t112 and t113): 3DMigoto leaves a custom shader's ps-tN bound, and the filter, which
// runs next and binds no t112 of its own, read the last frame's record there as the scene's depth (game build 27235210,
// ed_frame40248: a 6 x 1 texture of 1e30, every pixel as near as the cockpit). The filter binds t114 and t115 itself.
Texture2D<float4> WasLo : register(t114);
Texture2D<float4> WasHi : register(t115);

static const float RESEAT = 0.25;

bool readShip(Texture2D<float4> lo, Texture2D<float4> hi, out float4 v[6])
{
	bool ok = true;
	uint w, h;
	lo.GetDimensions(w, h);
	ok = w >= 6;
	[unroll]
	for (int i = 0; i < 6; i++) {
		float4 a = lo.Load(int3(i, 0, 0)), b = hi.Load(int3(i, 0, 0));
		v[i] = a;
		ok = ok && all(abs(a) < 1e29) && all(abs(b - a) <= 1e-6 * max(abs(a), 1));
	}
	return ok;
}

float3x3 turnOf(float4 q)
{
	q /= length(q);
	float x = q.x, y = q.y, z = q.z, w = q.w;
	return float3x3(1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w),
	                2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w),
	                2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y));
}

float4x4 inverse4(float4x4 m)
{
	float4x4 a = transpose(m);
	float s0 = a[0][0] * a[1][1] - a[1][0] * a[0][1], s1 = a[0][0] * a[1][2] - a[1][0] * a[0][2];
	float s2 = a[0][0] * a[1][3] - a[1][0] * a[0][3], s3 = a[0][1] * a[1][2] - a[1][1] * a[0][2];
	float s4 = a[0][1] * a[1][3] - a[1][1] * a[0][3], s5 = a[0][2] * a[1][3] - a[1][2] * a[0][3];
	float c5 = a[2][2] * a[3][3] - a[3][2] * a[2][3], c4 = a[2][1] * a[3][3] - a[3][1] * a[2][3];
	float c3 = a[2][1] * a[3][2] - a[3][1] * a[2][2], c2 = a[2][0] * a[3][3] - a[3][0] * a[2][3];
	float c1 = a[2][0] * a[3][2] - a[3][0] * a[2][2], c0 = a[2][0] * a[3][1] - a[3][0] * a[2][1];
	float det = s0 * c5 - s1 * c4 + s2 * c3 + s3 * c2 - s4 * c1 + s5 * c0;
	float4x4 b;
	b[0][0] = a[1][1] * c5 - a[1][2] * c4 + a[1][3] * c3;
	b[0][1] = -a[0][1] * c5 + a[0][2] * c4 - a[0][3] * c3;
	b[0][2] = a[3][1] * s5 - a[3][2] * s4 + a[3][3] * s3;
	b[0][3] = -a[2][1] * s5 + a[2][2] * s4 - a[2][3] * s3;
	b[1][0] = -a[1][0] * c5 + a[1][2] * c2 - a[1][3] * c1;
	b[1][1] = a[0][0] * c5 - a[0][2] * c2 + a[0][3] * c1;
	b[1][2] = -a[3][0] * s5 + a[3][2] * s2 - a[3][3] * s1;
	b[1][3] = a[2][0] * s5 - a[2][2] * s2 + a[2][3] * s1;
	b[2][0] = a[1][0] * c4 - a[1][1] * c2 + a[1][3] * c0;
	b[2][1] = -a[0][0] * c4 + a[0][1] * c2 - a[0][3] * c0;
	b[2][2] = a[3][0] * s4 - a[3][1] * s2 + a[3][3] * s0;
	b[2][3] = -a[2][0] * s4 + a[2][1] * s2 - a[2][3] * s0;
	b[3][0] = -a[1][0] * c3 + a[1][1] * c1 - a[1][2] * c0;
	b[3][1] = a[0][0] * c3 - a[0][1] * c1 + a[0][2] * c0;
	b[3][2] = -a[3][0] * s3 + a[3][1] * s1 - a[3][2] * s0;
	b[3][3] = a[2][0] * s3 - a[2][1] * s1 + a[2][2] * s0;
	return transpose(b / det);
}

void main(float4 at : SV_Position, out float4 o0 : SV_Target0)
{
	float4 n[6], w[6];
	bool ok = readShip(NowLo, NowHi, n) && readShip(WasLo, WasHi, w);
	float3 relN = n[0].xyz, relW = w[0].xyz;
	float sN = n[0].w, sW = w[0].w;
	ok = ok && sN > 0 && abs(sW - sN) <= 1e-4 * sN;
	ok = ok && abs(length(n[1]) - 1) < 0.01 && abs(length(w[1]) - 1) < 0.01;
	float3x3 rN = turnOf(n[1]), rW = turnOf(w[1]);
	// the camera's place in the ship: R^T (camera - place) / s
	float3 eyeN = mul(-relN, rN) / sN, eyeW = mul(-relW, rW) / sW;
	ok = ok && length(eyeN - eyeW) < RESEAT;
	// VP as a 4 x 4 on (x, y, z, 1): its columns are cb1 rows 269 to 272
	float4x4 vpN = transpose(float4x4(n[2], n[3], n[4], n[5])), vpW = transpose(float4x4(w[2], w[3], w[4], w[5]));
	float3x3 k = mul(rW, transpose(rN)) * (sW / sN);
	float3 t = relW - mul(k, relN);
	float4x4 a = float4x4(float4(k[0], t.x), float4(k[1], t.y), float4(k[2], t.z), float4(0, 0, 0, 1));
	float4x4 way = mul(vpW, mul(a, inverse4(vpN)));
	int i = int(at.x);
	o0 = i < 4 ? (ok ? way[i] : 0) : float4(ok ? 1 : 0, length(eyeN - eyeW), 0, 0);
}
