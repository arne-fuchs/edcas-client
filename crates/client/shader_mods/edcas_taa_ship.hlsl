// EDCAS's temporal anti-aliasing (client 0.43.365): the ship's record, written (see edcas_taa_ship_vs.hlsl). Target 0
// blends by the least value, target 1 by the most.
// The inputs in the vertex shader's order: D3D11 pairs them by register.
void main(nointerpolation float4 data : TEXCOORD0, float4 pos : SV_Position, out float4 lo : SV_Target0, out float4 hi : SV_Target1)
{
	lo = data;
	hi = data;
}
