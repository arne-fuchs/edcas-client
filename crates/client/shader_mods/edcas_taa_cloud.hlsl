// EDCAS's temporal anti-aliasing (client 0.43.470): the depth a pixel of cloud moves by, for the marking pass and the
// filter (both include this; CloudDist is their t126). The clouds' pass (edcas_clouds_final.hlsl) writes per texel of its
// half-size picture how far the clouds are along the view axis (x, log2 of metres) and how much of them is seen (y).
// Returns the depth buffer's value for that distance (near plane over metres) where the 4 x 4 texels round the place
// (those the composite lays on it) hold cloud in front of what the depth shows, else z as it is.
// From a tenth on: clouds over a planet's disc seen from orbit hide 17 to 32 % of it, and at a threshold of a third they went
// by the ground's way and stood 1.1 px behind (capture 264533).
float cloudDepth(float2 uv, float z, float nearPlane)
{
	uint cw, ch;
	CloudDist.GetDimensions(cw, ch);
	if (cw < 2 || nearPlane <= 0)
		return z;
	int2 base = int2(floor(uv * float2(cw, ch) - 0.5));
	float sum = 0, weight = 0, most = 0;
	[unroll] for (int y = -1; y <= 2; y++)
		[unroll] for (int x = -1; x <= 2; x++) {
			float2 c = CloudDist.Load(int3(clamp(base + int2(x, y), 0, int2(cw, ch) - 1), 0));
			sum += c.x * c.y;
			weight += c.y;
			most = max(most, c.y);
		}
	if (most < 0.1)
		return z;
	float cloud = nearPlane / exp2(sum / weight);
	return cloud > z ? cloud : z;
}
