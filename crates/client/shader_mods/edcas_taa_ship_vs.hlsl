// EDCAS's temporal anti-aliasing (client 0.43.365, README.md "Temporal anti-aliasing"): the ship's record, read at the
// cockpit's own draw. edcas.ini runs this as points in place of the cockpit's draw (draw = from_caller), with the game's
// buffers still bound: t33 the instance records (336 bytes each), cb1 the camera (rows 269 to 272 the view and
// projection, row 274 the camera's place; one lower since game build 27235210), and the vertex buffer's INSTANCEANDMODELDATAINDEX, the record the draw uses.
// Record layout (captures 45207 to 45209, scripts/ed-shader/history/setup.md 2026-12-09): uint 0 the number of bones
// (0: rigid), 1 the scale (float), 2 and 3 the turn as four 16-bit parts (q = u * 2 / 65535 - 1; x y z w), 4 to 6 the
// place in the world (floats). The game places a cockpit vertex at s R p + place - camera.
// Each point writes one of six texels of ResourceEdcasTaaShipLo and ...Hi (edcas_taa_ship.hlsl), by its vertex's
// number: 0 the place relative to the camera and the scale, 1 the turn, 2 to 5 the rows 269 to 272. Both targets
// take every draw's values, Lo the least and Hi the most: where they differ, two draws named different records or
// cameras in one frame (another ship's cockpit, a second view), and edcas_taa_way.hlsl falls back.
struct Record { uint4 part[21]; };
StructuredBuffer<Record> Records : register(t33);
cbuffer Camera : register(b1) { float4 cb1[275]; }

// A record counts as the ship's round the camera when it is rigid and its place is this near the camera (the ship's
// own record was 0.30 m off in all three captures; another ship's never comes this close).
static const float NEAR_RECORD = 3;

void main(uint2 index : INSTANCEANDMODELDATAINDEX, uint vertex : SV_VertexID,
	out nointerpolation float4 data : TEXCOORD0, out float4 pos : SV_Position)
{
	uint4 a = Records[index.x].part[0];
	float3 place = asfloat(Records[index.x].part[1].xyz);
	float scale = asfloat(a.y);
	float3 rel = place - cb1[274].xyz;
	uint slot = vertex % 6;
	float4 turn = float4(a.z & 0xffff, a.z >> 16, a.w & 0xffff, a.w >> 16) * (2.0 / 65535) - 1;
	data = slot == 0 ? float4(rel, scale) : slot == 1 ? turn : cb1[267 + slot];
	bool ship = a.x == 0 && scale > 0 && all(abs(rel) < NEAR_RECORD);
	// the slot's texel in a target 6 wide and 1 high; elsewhere off the target (dropped)
	pos = float4(ship ? (slot + 0.5) / 3 - 1 : -2, 0, 0.5, 1);
}
