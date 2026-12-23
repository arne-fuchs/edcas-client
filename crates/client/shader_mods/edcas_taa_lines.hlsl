// EDCAS's temporal anti-aliasing (client 0.43.471): marks the streaks Elite draws with its plain line shader (vertex shader
// 9342fd3ecea482e9: lines at no depth, 70 of them flying outward in front of a ship near a planet) in the hull's mask, 0.25.
// edcas.ini runs this after the draw with the game's own vertices. The filter shows a marked pixel as drawn.
float4 main() : SV_Target0
{
	return 0.25;
}
