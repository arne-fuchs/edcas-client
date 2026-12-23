// EDCAS's temporal anti-aliasing (client 0.43.409, README.md "Temporal anti-aliasing"): how the far world moved on its
// own since the frame before, from the planet's own place. In supercruise the camera stays in the cockpit and the game
// moves the world past it: the camera's rows (692 to 698) know the turn, not the ship's way, so a planet flown past was
// read back 3 pixels a frame off and smeared (capture 86969: 906 km/s, a planet 6000 km off).
// The ground shaders' cb2[12] is the planet's centre from the camera in metres, world axes, and its radius (to 1 km of
// the depth buffer in that capture); edcas.ini keeps this frame's (ResourceEdcasPlanetCb2) and the frame before's. Since
// client 0.43.466 also from the ground in the surface scanner's colours, which other shaders draw (captures 286144 to
// 286146), and whether or not a sky pass ended before the filter (319303: the place was kept, this pass left out). All
// far bodies move past the camera by the same way, so one planet tells it for every pixel of them.
// Writes ResourceEdcasTaaPlanet, 1 x 1: xyz is what the filter adds, times the pixel's depth, to the look back's x, y
// and w (the way the centre came, through the view-projection's columns, over the near plane's z); w 1 when it holds,
// else 0. It does not hold when the frame before had no ground, drew another planet first (another radius), or the
// centre jumped by more than a twentieth of its distance (a jump's end, a moved origin).
cbuffer SceneRows : register(b11) { float4 scene[272]; };   // the ground draw's vs-cb1: rows 269 to 271, the columns
cbuffer NowRows : register(b12) { float4 now[13]; };        // its ps-cb2 this frame
cbuffer WasRows : register(b13) { float4 was[13]; };        // and the frame before's
Texture1D<float4> IniParams : register(t120);

float4 main() : SV_Target0
{
	float3 c = now[12].xyz, way = was[12].xyz - c;
	float radius = now[12].w, near = IniParams.Load(int2(699, 0)).x;
	if (!(near > 0 && radius > 1e5 && abs(was[12].w - radius) <= 0.5 && length(way) < 0.05 * length(c)))
		return 0;
	float3 q = way.x * scene[269].xyw + way.y * scene[270].xyw + way.z * scene[271].xyw;
	return float4(q / near, 1);
}
