// EDCAS's temporal anti-aliasing (client 0.43.407, README.md "Temporal anti-aliasing"): the ship's own hull outside the
// cockpit, marked. The filter counts what is nearer than 30 m as the ship round the camera; the hull seen through the
// canopy is farther (30 to 150 m, capture 94983), was read back as the outside world and smeared in turns. edcas.ini
// runs this after each of the hull's draws (vertex shader 94a33c1285b1379f), with the game's vertex shader and buffers:
// the same triangles again, at the depth the draw just wrote. The draw is the own ship's when its record's turn is the
// cockpit's, to the last of its 16 bits (all 4 hull draws of capture 94983 with the cockpit's place and 4 more parts
// with their own places carried the same four numbers); another ship or a station does not.
// The pixel writes 1 into ResourceEdcasTaaHull, which the filter reads at t123.
struct Record { uint4 part[21]; };
StructuredBuffer<Record> Records : register(t124);
// The cockpit's record (edcas_taa_ship*.hlsl), texel 1 the turn; Lo and Hi differ, or are +-1e30, when there is none.
Texture2D<float4> Lo : register(t125);
Texture2D<float4> Hi : register(t126);

// The first output of the game's hull vertex shader: the record's number in the low 31 bits.
float4 main(nointerpolation uint id : __USER_VERTEX_FACEINVARIANT) : SV_Target0
{
	uint4 a = Records[id & 0x7fffffff].part[0];
	float4 turn = float4(a.z & 0xffff, a.z >> 16, a.w & 0xffff, a.w >> 16) * (2.0 / 65535) - 1;
	float4 lo = Lo.Load(int3(1, 0, 0)), hi = Hi.Load(int3(1, 0, 0));
	if (!(all(abs(turn - lo) < 2e-5) && all(abs(turn - hi) < 2e-5)))
		discard;
	return 1;
}
