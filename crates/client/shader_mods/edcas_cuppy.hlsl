// Cuppy, the flight companion (docs/cuppy/README.md, stage 3): a round core with two pill eyes and a ring of
// three plates, drawn in thin teal lines over the finished frame (the back buffer, from [Present]) as the info
// panel is. Nothing is a picture: every shape is a formula, the same ones as docs/cuppy/preview.html, whose
// numbers the owner agreed on 2026-12-18. A mood is a row of numbers; a change of mood blends them.
//
// The polish of 2026-12-20 (the page's "After"; docs/cuppy/LOOK-RESEARCH.md says why): a dark backing behind the
// face and round every line; on a change the eyes go first, the plates follow, pass their goal and settle, and
// the core dips once; eyes that rest and dart, a blink that shuts fast and opens slower; breath in two rhythms
// and a hover; Worried ducks, shivers and glances; the eyes turn to the bubble while it types. A shader keeps
// nothing between frames: each of these is a formula of the time, of the seconds since the mood changed (both
// from edcas.ini), or of a number picked by the count of a time slot (`hash`).
//
// Row 621: x across and y down, 0 to 1 over the room Cuppy has; z its size (1 = a core of 25 pixels' radius at a
// picture height of 1080); w the strength of the feeling, 0 to 1.
// Row 622: x the mood it comes from and y the mood it goes to (0 idle, 1 happy, 2 alert, 3 thinking, 4 worried,
// 5 asleep); z the seconds since that change; w the time in seconds.
// Row 623: x the ring's turn in radians (edcas.ini adds it up frame by frame: a mood sets its speed); y the
// seconds since Cuppy began to say its line, z that line's serial number (0: it said nothing).
// Row 624: x the seconds the bubble stays longer per letter of its line, by the player's reading time (client
// `CuppyReading::per_letter`: 0, 1/15 or 2/15); the client's `bubble_time` counts the same. y 1: Cuppy stands in the
// ship's HUD (client 0.43.481, the owner 2026-12-22): where edcas_cuppy_anchor.hlsl found Elite's compass this frame,
// Cuppy stands on the scanner's other side, as large as the compass, tilted as its piece of the HUD is, and drawn as
// the compass is: thin lines in the HUD's colour, a faint glass disc and two brackets, no dark backing. Its colour is
// the compass ring's as Elite makes it (Anchor texel 3) with EDCAS's HUD colours put on as the panels' copies of
// hud.py do (`hud_look`). Where the scanner is not drawn (on foot, the SRV, looking far aside) it is not drawn either
// (0.43.483, the owner: "Either he is next to the scanner visible or not"); row 621 places it only with y 0.
//
// The speech bubble (stage 4): Bubble is a picture of the line's text the client paints (cuppy.rs
// `paint_bubble`, a live texture as the info panel's): alpha is the letters' cover, red the letter's number in
// the line, and the last pixel holds the line's serial number, its letters, half the text's width and its height.
// The text types in at 38 letters a second by showing the letters whose number is below the count; the frame is
// drawn here, grows in over 0.2 s, stays 4.5 s after the last letter (and row 624's time per letter more) and
// fades in 0.3 s. Nothing shows while the
// picture's serial is not the one row 623 names: the picture and the number come by two files.
Texture2D<float4> Bubble : register(t111);
// edcas_cuppy_anchor.hlsl's five texels: Cuppy's square (texel 0), middle (texel 2) and colour (texel 3), 0 where not drawn
Texture2D<float4> Anchor : register(t112);
// One pixel, 1 once Cuppy's core is in the picture: EDCAS's DLL tells the client (edcas.ini ResourceEdcasCuppySeen,
// report_file), which has Cuppy speak only while it can be seen (client 0.43.500, the owner 2026-12-23).
RWTexture2D<unorm float4> Seen : register(u7);
Texture1D<float4> IniParams : register(t120);

static const float3 TEAL = float3(0.345, 0.902, 0.831);  // #58e6d4
static const float BEAT = 1.5;     // an alarm's beats per second (the alert mood)
static const float REACH = 3.6;    // how far from the core's middle anything is drawn, in core radii
static const int SEGMENTS = 40;    // a plate is a line of this many pieces: a spike's corner falls on a joint
static const float TYPING = 38;    // letters a second
static const float STAYS = 4.5;    // seconds the bubble stays after its last letter
static const float3 BUBBLE_FILL = float3(0.031, 0.102, 0.102);  // rgb(8, 26, 26), at 0.85
// The compass ring's colour in Elite's own HUD, where the anchor has none: its texel (255, 123, 18) to the power 1.6.
static const float3 ELITE_ORANGE = float3(1, 0.31, 0.006);
// The compass in its piece of the HUD: a square of 81 texels, its ring 36 from the middle.
static const float COMPASS_RING = 36.0 / 81.0;
static const float SIDE = 1.2;
// The colour of the lines and the bubble's frame and text: TEAL, or in the HUD the compass's (set in main).
static float3 ink = TEAL;

// The moods' numbers (preview.html MOODS and MOODS2; `turn` is edcas.ini's, `step` no mood uses).
// A: wave, spike (the plate's shape), amp (its height), spread (the ring's radius).
// B: flicker, squares, pile, pulse. C: the eyes' height, width, arc (a smile) and tilt (negative: the tops lean
// together). E: the look upward and sideways, how much the core ducks, how much lower it sits.
// DUR: the seconds into a mood (edcas.ini's $cuppy_blend is the same row). POP: the core's dip on arriving.
static const float4 A[6] = { float4(0, 0, 0, 1), float4(1, 0, 0.20, 1.16), float4(0, 1, 0.30, 1.06), float4(0, 0, 0, 1.04), float4(0.5, 0, 0.06, 0.86), float4(0, 0, 0, 1) };
static const float4 B[6] = { float4(0, 0, 0, 0), float4(0, 0, 0, 0), float4(0, 0, 0, 1), float4(0, 1, 0, 0), float4(1, 0, 0, 0), float4(0, 0, 1, 0) };
static const float4 C[6] = { float4(1, 1, 0, 0), float4(0.85, 1, 1, 0), float4(1.35, 0.9, 0, 0), float4(1, 1, 0, 0), float4(0.82, 1, 0, -0.45), float4(0.10, 1.15, 0, 0) };
static const float4 E[6] = { float4(0, 0, 0, 0), float4(0, 0, 0, -0.04), float4(0, 0, 0, 0), float4(0.22, 0.07, 0, 0), float4(0, 0, 0.06, 0.05), float4(-0.1, 0, 0.04, 0.08) };
static const float DUR[6] = { 0.45, 0.40, 0.20, 0.40, 0.35, 0.90 };
static const float POP[6] = { 0.05, 0.09, 0.08, 0.05, 0.06, 0 };

struct Mood
{
	float wave, spike, amp, spread, flicker, squares, pile, pulse, h, w, arc, tilt, up, side, squash, sink;
};

float ease(float k)
{
	return k * k * (3 - 2 * k);
}

// A number from 0 to 1 that belongs to `n` (the count of a time slot): the same all through the slot.
float hash(float n)
{
	return frac(sin(n * 12.9898) * 43758.5453);
}

// Where the eyes rest in the calm slot `s`, in core radii: mostly on the pilot, else a spot a little aside.
float2 calm_spot(float s)
{
	return hash(s + 3.1) < 0.55 ? 0 : float2((hash(s + 17.3) * 2 - 1) * 0.10, (hash(s + 41.7) * 2 - 1) * 0.04);
}

// One blink, `x` seconds after its start: shut in 0.06 s, shut for 0.04 s, open again in 0.20 s.
float lid(float x)
{
	return saturate(x / 0.06) * (1 - ease(saturate((x - 0.10) / 0.20)));
}

// The dark edge round a line `d` pixels away that is `width` wide: `reach` pixels of it.
float shade(float d, float width, float reach)
{
	float x = max(d - 0.5 * width, 0) / (1.2 * reach);
	return 0.42 * exp(-x * x);
}

float tri(float x)
{
	return 2 * abs(2 * (x - floor(x + 0.5))) - 1;
}

// A plate's point round a core of radius 1 at (0, 0): u runs from -1 to 1 along the plate, k is the plate.
float2 plate_point(float u, float k, Mood m, float strength, float t, float ring, float beat)
{
	float a = ring + k * 2.0944 + u * 0.86;
	float ends = sqrt(max(0, 1 - u * u));  // the shape dies out at a plate's ends
	float shape = m.wave * sin(u * 9.42 + t * 3 + k * 2.1) + m.spike * (tri(u * 2.5 + 0.25) * 0.5 + 0.5) * 1.6;
	float jitter = m.flicker * 0.03 * sin(t * 37 + k * 5 + u * 3);
	float b = m.pulse * beat;
	float r = 1.42 * (m.spread + 0.10 * b) + m.amp * (1 - 0.45 * m.pulse + 0.85 * b) * (0.4 + 0.6 * strength) * 1.9 * shape * ends + jitter;
	float2 p = float2(cos(a), sin(a)) * r;
	// asleep: the plates settle into a small pile under the core
	float2 pile = float2(u * (0.78 - k * 0.16), 1.36 + k * 0.17 - 0.07 * (1 - u * u));
	return lerp(p, pile, m.pile);
}

float segment(float2 p, float2 a, float2 b)
{
	float2 pa = p - a, ba = b - a;
	return length(pa - ba * saturate(dot(pa, ba) / max(dot(ba, ba), 1e-9)));
}

float2 turned(float2 p, float angle)
{
	float s = sin(angle), c = cos(angle);
	return float2(c * p.x + s * p.y, c * p.y - s * p.x);
}

// A line `width` pixels wide at `d` pixels from its middle, with the glow a canvas shadow of `blur` pixels gives it.
float stroke(float d, float width, float blur)
{
	float sigma = max(blur * 0.5, 0.5);
	return saturate(saturate(width * 0.5 - d + 0.5) + width / (sigma * 2.507) * exp(-d * d / (2 * sigma * sigma)));
}

// A filled shape `d` pixels outside its edge (negative inside), with its glow.
float filled(float d, float blur)
{
	float sigma = max(blur * 0.5, 0.5);
	return saturate(saturate(0.5 - d) + 0.5 * exp(-max(d, 0) / sigma));
}

// Cuppy at the pixel `q` (in core radii from its place's middle, y down): x its teal cover, y the dark backing's,
// both 0 to 1. `talk`: x how much it looks at its bubble, y the side the bubble is on, z how much the eyes widen.
float2 cuppy(float2 q, float R, float4 place, float4 state, float3 talk)
{
	float strength = saturate(place.w);
	float since = max(state.z, 0), t = state.w;
	float ring = IniParams.Load(int2(623, 0)).x;
	int from = clamp(int(state.x + 0.5), 0, 5), to = clamp(int(state.y + 0.5), 0, 5);
	// The eyes lead: they are there in half the time. The body starts a moment later, and the plates' shape
	// goes 15 % past its goal and comes back.
	float x = saturate((since - 0.15 * DUR[to]) / (0.85 * DUR[to]));
	float ke = ease(saturate(since / (0.5 * DUR[to]))), ks = ease(x);
	float kb = 1 + 3.2 * (x - 1) * (x - 1) * (x - 1) + 2.2 * (x - 1) * (x - 1);
	float4 a4 = lerp(A[from], A[to], kb), b4 = lerp(B[from], B[to], ks), c4 = lerp(C[from], C[to], ke);
	Mood m;
	m.wave = a4.x; m.spike = a4.y; m.amp = a4.z; m.spread = a4.w;
	m.flicker = b4.x; m.squares = b4.y; m.pile = b4.z; m.pulse = b4.w;
	m.h = c4.x; m.w = c4.y; m.arc = c4.z; m.tilt = c4.w;
	m.up = lerp(E[from].x, E[to].x, ke); m.side = lerp(E[from].y, E[to].y, ke);
	m.squash = lerp(E[from].z, E[to].z, ks); m.sink = lerp(E[from].w, E[to].w, ks);
	// The core's dip on arriving: down, a spring back, rest.
	float pop = -POP[to] * sin(since * 16) * exp(-since * 4);
	// The beat: 1 at its start, dying out fast; it starts with the mood.
	float beat = exp(-5 * frac(since * BEAT));

	// It hovers, and (worried) shivers in short bursts; asleep it lies still.
	float calm = (1 - m.pile) * (1 - 0.7 * m.pulse);
	float bob = (0.045 * sin(t * 0.9 + 0.3) + 0.02 * sin(t * 0.37)) * calm;
	float burst = max(0, sin(t * 3.9));
	float shiver = m.flicker * (0.4 + 0.6 * strength) * 0.05 * sin(t * 56) * burst * burst * burst * burst;
	q -= float2(shiver, bob + m.sink);
	// Breath in two rhythms; asleep slower and deeper. The plates follow a third of a second later.
	float late = t - 0.35;
	float breath = 1 + lerp(0.022 * sin(t * 1.3) + 0.008 * sin(t * 0.53 + 1), 0.035 * sin(t * 0.9), m.pile);
	float after = lerp(0.022 * sin(late * 1.3) + 0.008 * sin(late * 0.53 + 1), 0.035 * sin(late * 0.9), m.pile);
	// Now and then while idle, a ripple runs through the plates once.
	float slot = floor(t / 23), into = t - (slot * 23 + 2 + 18 * hash(slot + 7.7));
	float idle = saturate((1 - m.squares) * (1 - m.pile) * (1 - m.pulse) * (1 - m.flicker) * (1 - m.arc));
	float wave = sin(3.14159 * into / 1.4);
	float ripple = hash(slot + 1.9) < 0.7 && into > 0 && into < 1.4 ? idle * wave * wave : 0;
	m.wave += ripple; m.amp += 0.045 * ripple; m.spread += 0.6 * after;

	float line_px = max(1.5, R * 0.055), reach = max(2, R * 0.12);
	float alpha = 0;

	// The core, breathing; it keeps its area when it ducks. (An ellipse this near a circle: its line is at most
	// a tenth wider or thinner than a true one.)
	float sy = 1 - m.squash + pop;
	float core = (length(q * float2(sy, 1 / sy)) - breath) * R;
	float inside = saturate(0.5 - core);
	alpha = inside * (0.10 + 0.22 * m.pulse * beat);
	alpha += (1 - alpha) * stroke(abs(core), line_px, R * 0.5);

	// The plates: lines, and (thinking) small squares that turn and light up one after the other.
	float flick = 1 - m.flicker * 0.35 * (0.5 + 0.5 * sin(t * 23) * sin(t * 7.3));
	float lines = 1e9, squares = 1e9, lit_squares = 0;
	[loop] for (int plate = 0; plate < 3; plate++) {
		float2 before = plate_point(-1, plate, m, strength, t, ring, beat);
		[loop] for (int i = 1; i <= SEGMENTS; i++) {
			float2 here = plate_point(i * (2.0 / SEGMENTS) - 1, plate, m, strength, t, ring, beat);
			lines = min(lines, segment(q, before, here));
			before = here;
		}
		[loop] for (int j = 0; j < 4; j++) {
			float2 p = turned(q - plate_point((j - 1.5) / 2, plate, m, strength, t, ring, beat), t * 2.4 + j + plate);
			float2 e = abs(p) - 0.125;
			float d = abs(length(max(e, 0)) + min(max(e.x, e.y), 0));
			float lit = 0.5 + 0.5 * cos(6.2832 * ((plate * 4 + j) / 12.0 - t * 0.7));
			lit_squares = max(lit_squares, stroke(d * R, line_px, R * 0.5) * (0.55 + 0.45 * lit * lit));
			squares = min(squares, d);
		}
	}
	alpha += (1 - alpha) * stroke(lines * R, line_px * 1.25, R * 0.5) * (1 - m.squares) * flick;
	alpha += (1 - alpha) * lit_squares * m.squares;

	// The backing: the face filled dark, and a dark edge round the core's line and the plates. Over a dark
	// picture it cannot be seen; over a bright dashboard the teal holds.
	float dark = 1 - (1 - 0.45 * inside) * (1 - shade(abs(core), line_px, reach))
		* (1 - shade(lines * R, line_px * 1.25, reach) * (1 - m.squares) * flick) * (1 - shade(squares * R, line_px, reach) * m.squares);

	// The eyes: two pills; happy they become arcs. A blink falls somewhere in each slot of 4.5 seconds, by the
	// slot's number, and in about one slot of five a second one follows; an alarmed Cuppy stares.
	float blinks = floor(t / 4.5);
	float at = t - (blinks * 4.5 + 0.5 + 3.5 * hash(blinks));
	float blink = max(lid(at), hash(blinks + 9.1) < 0.22 ? lid(at - 0.34) : 0) * (1 - m.pulse);
	float open = max(0.08, 1 - blink);
	// The look: it rests on a spot, then darts to the next (calm: every 2.6 s; worried: every 0.85 s, never on
	// the pilot); none asleep or alarmed; on the bubble while that types.
	float cs = floor(t / 2.6), ns = floor(t / 0.85);
	float2 look = lerp(calm_spot(cs - 1), calm_spot(cs), ease(saturate((t - cs * 2.6) / 0.10)));
	float2 glance = float2(lerp(hash(ns + 4.3), hash(ns + 5.3), ease(saturate((t - ns * 0.85) / 0.07))) * 0.26 - 0.13, 0.02);
	look = lerp(look, glance, m.flicker) * (1 - m.pile) * (1 - m.pulse);
	look = lerp(look, float2(talk.y * 0.11, 0), talk.x);
	float w = 0.22 * m.w, h = max(0.62 * m.h * (1 + 0.14 * m.pulse * beat + talk.z) * open * (1 + pop), 0.06);
	float ey = (-0.05 - m.up + look.y) * sy;
	[unroll] for (int eye = 0; eye < 2; eye++) {
		float side = eye * 2 - 1;
		float2 p = q - float2(side * 0.30 + look.x + m.side, ey);
		float2 pt = turned(p, side * m.tilt);
		float r = min(w, h) * 0.5;
		float2 e = abs(pt) - float2(w, h) * 0.5 + r;
		float pill = length(max(e, 0)) + min(max(e.x, e.y), 0) - r;
		alpha += (1 - alpha) * filled(pill * R, R * 0.35) * (1 - m.arc);
		// The smile: an arc open downward, 0.38 pi to either side of straight up.
		float2 pa = float2(abs(p.x), 0.17 - p.y);
		float arc = (0.3681 * pa.x > 0.9298 * pa.y ? length(pa - float2(0.9298, 0.3681) * 0.23) : abs(length(pa) - 0.23)) - w * 0.45;
		alpha += (1 - alpha) * filled(arc * R, R * 0.35) * m.arc;
	}
	return float2(alpha, dark);
}

// The speech bubble's colour and cover (premultiplied) at the pixel `pos`; Cuppy's middle is at `centre`.
// `talk` is for Cuppy's eyes (see `cuppy`): they turn to the bubble while it types and half a second longer.
float4 bubble(float2 pos, float2 centre, float2 target, float R, float size, float age, float serial, float reading, out float3 talk)
{
	talk = 0;
	int2 last;
	Bubble.GetDimensions(last.x, last.y);
	last -= 1;
	float4 facts = Bubble.Load(int3(last, 0)) * 255;  // serial, letters, half the text's width, its height
	float stays = facts.y / TYPING + STAYS + facts.y * max(reading, 0);
	if (serial < 0.5 || abs(facts.x - serial) > 0.5 || age < 0 || age > stays + 0.3)
		return 0;
	float shown = min(1, age / 0.2) * saturate((stays + 0.3 - age) / 0.3);
	float px = target.y / 1080.0;            // one pixel of a picture 1080 high
	float ts = max(1, size * 0.6) * px;      // the text's scale: 1:1 at Cuppy's planned size
	float2 text = float2(facts.z * 2, facts.w) * ts;
	float pad = 10.5 * ts;
	float2 box = text + 2 * pad;
	float gap = R * 2.3 + 16 * px;
	// To Cuppy's right; to its left where the picture ends before the bubble does.
	float side = centre.x + gap + box.x > target.x - 8 * px ? -1 : 1;
	talk = float3(ease(saturate(age / 0.15)) * (1 - ease(saturate((age - facts.y / TYPING - 0.5) / 0.25))), side, 0.10 * exp(-age * 5));
	float grown = box.x * shown * shown * (3 - 2 * shown);
	// p: from the bubble's corner next to Cuppy, x away from Cuppy, y down.
	float2 p = float2((pos.x - centre.x) * side - gap, pos.y - (centre.y - box.y * 0.5));
	float2 half_box = float2(grown, box.y) * 0.5;
	float radius = min(8 * ts, min(half_box.x, half_box.y));
	float2 e = abs(p - half_box) - half_box + radius;
	float d = length(max(e, 0)) + min(max(e.x, e.y), 0) - radius;  // outside the frame's edge
	if (d > 14 * px + 14 * ts)
		return 0;
	float4 colour = float4(BUBBLE_FILL, 1) * 0.85 * saturate(0.5 - d);
	// The frame and its tail toward Cuppy.
	float2 tip = float2(-12 * ts, box.y * 0.5);
	float edge = min(abs(d), min(segment(p, float2(0, tip.y - 7 * ts), tip), segment(p, float2(0, tip.y + 7 * ts), tip)));
	float frame = stroke(edge, 1.5 * px, 10 * px);
	colour = float4(ink, 1) * frame + colour * (1 - frame);
	// The text: a letter shows once the typing has reached its number.
	float2 at = float2(side > 0 ? p.x - pad : box.x - p.x - pad, p.y - pad) / ts;  // in the picture's pixels
	if (all(at >= 0) && at.x < facts.z * 2 + 1 && at.y < facts.w + 1 && p.x < grown) {
		float2 f = frac(at - 0.5);
		int2 i = int2(floor(at - 0.5));
		float4 a = Bubble.Load(int3(clamp(i, 0, last), 0)), b = Bubble.Load(int3(clamp(i + int2(1, 0), 0, last), 0));
		float4 c = Bubble.Load(int3(clamp(i + int2(0, 1), 0, last), 0)), g = Bubble.Load(int3(clamp(i + int2(1, 1), 0, last), 0));
		float typed = floor(age * TYPING);
		// Each of the four pixels counts only if its own letter is typed: a number is not a thing to blend.
		float4 covers = float4(a.a, b.a, c.a, g.a) * step(float4(a.r, b.r, c.r, g.r) * 255, typed - 0.5);
		float cover = lerp(lerp(covers.x, covers.y, f.x), lerp(covers.z, covers.w, f.x), f.y);
		colour = float4(ink, 1) * cover + colour * (1 - cover);
	}
	return colour * shown;
}

// A ramp from 0 at `lo` to 1 at `hi` (down when `lo` > `hi`), as hud.py's `ramp`.
float ramp(float x, float lo, float hi)
{
	return saturate((x - lo) / (hi - lo));
}

// EDCAS's HUD colours on Elite's colour `e` at the pixel `pos`, as the panels' copies of hud.py do it (`hud`: the
// turn of the hue and the brightness of row 534, the part's own colour of row 544 faded by row 547, and only Elite's
// orange family taking that look, `accent_block`; the accents' own colours are left out: the compass is orange).
float3 hud_look(float3 e, float2 pos, float2 target)
{
	float3 x = e;
	float4 turn = IniParams.Load(int2(534, 0));
	if (abs(turn.x) + abs(turn.y) > 0) {
		float s, c;
		sincos(radians(turn.x), s, c);
		float grey = dot(x, 1.0 / 3);
		x = max(x * c + (x.zxy - x.yzx) * s * 0.57735 + (1 - c) * grey, 0) * max(turn.y + 1, 0);
	}
	float4 own = IniParams.Load(int2(544, 0));
	float4 fade = IniParams.Load(int2(547, 0));
	if (fade.x > 0.5) {
		float f = saturate(fade.x > 1.5 ? 1 - pos.y / target.y : pos.x / target.x);
		float k1 = max(own.y, max(own.z, own.w)), k2 = max(fade.y, max(fade.z, fade.w));
		float k = k1 + (k2 - k1) * f;
		own.yzw = lerp(own.yzw, fade.yzw, f);
		own.yzw *= k / max(max(own.y, max(own.z, own.w)), 0.0001);
	}
	float taken = max(own.y, max(own.z, own.w));
	if (taken > 0)
		x = x - x * min(taken, 1) + own.yzw * max(x.r, max(x.g, x.b));
	// x598 1: every colour takes the part's look; otherwise only the orange family does
	if (abs(IniParams.Load(int2(598, 0)).x - 1) > 0.5) {
		float hi = max(e.r, max(e.g, e.b)), lo = min(e.r, min(e.g, e.b)), span = max(hi - lo, 0.000001);
		float3 h = (e.yzx - e.zxy) / span + float3(0, 2, 4);
		float hue = e.r >= hi ? (h.x < 0 ? h.x + 6 : h.x) : (e.g >= hi ? h.y : h.z);
		float orange = ramp(hue, 4.5 / 60, 6.5 / 60) * ramp(hue, 48.0 / 60, 36.0 / 60) * ramp((hi - lo) / max(hi, 0.000001), 0.15, 0.35);
		x = e + (x - e) * orange;
	}
	return x;
}

float4 main(float2 uv : TEXCOORD0, float4 position : SV_Position) : SV_Target
{
	float4 place = IniParams.Load(int2(621, 0));
	float4 state = IniParams.Load(int2(622, 0));
	float4 more = IniParams.Load(int2(623, 0));
	float4 extra = IniParams.Load(int2(624, 0));
	if (place.z <= 0)
		discard;
	float2 target = position.xy / max(uv, 1e-6);  // the picture's size in pixels
	float R = 25 * place.z * target.y / 1080.0;
	float2 room = REACH * R;
	float2 centre = room + saturate(place.xy) * (target - 2 * room);
	float2 q = (position.xy - centre) / R;  // in core radii, y down
	// In the HUD: the compass's square mirrored (its corners' x turned round), Cuppy's plates on its ring.
	float4 middle = Anchor.Load(int3(2, 0, 0));
	middle.xy *= target;  // the anchor has fractions of the picture
	float4 ring_colour = Anchor.Load(int3(3, 0, 0));
	// The square of the compass's size at Cuppy's place, twisted with the speed number's column: its area, stood
	// upright. SIDE: the compass's own square is 1.19 to 1.23 times that square's side (four captures, 2026-12-22),
	// as the compass's flat piece faces the eye more than the column does.
	float4 axes = Anchor.Load(int3(0, 0, 0)) * target.xyxy;
	float det = abs(axes.x * axes.w - axes.y * axes.z) * SIDE * SIDE;
	float2 ax = float2(sqrt(det), 0), ay = float2(0, sqrt(det));
	bool hud = extra.y > 0.5 && middle.z > 0.5 && det > 16 && all(abs(middle.xy - target * 0.5) < target);
	// In the HUD or not at all (the owner, 2026-12-22): no scanner this frame, no Cuppy, not the free place.
	if (extra.y > 0.5 && !hud)
		discard;
	if (hud) {
		centre = middle.xy;
		R = COMPASS_RING * length(ax) / 1.42 * clamp(place.z, 0.5, 3);
		float2 st = mul(float2x2(ay.y, -ay.x, -ax.y, ax.x), position.xy - centre) / det;  // -0.5 .. 0.5 over the square
		q = float2(st.x * length(ax), st.y * length(ay)) / R;
		float3 e = ring_colour.w > 0.5 ? ring_colour.rgb : ELITE_ORANGE;
		ink = hud_look(e, centre, target) * 0.85;
		ink /= max(1, max(ink.r, max(ink.g, ink.b)));
	}
	float3 talk;
	float4 colour = bubble(position.xy, centre, target, R, place.z, more.y, more.z, extra.x, talk);
	if (colour.a <= 0 && any(abs(q) > REACH))
		discard;
	float2 body = all(abs(q) <= REACH) ? cuppy(q, R, place, state, talk) : 0;
	if (hud) {
		// The compass's look: no dark backing, a faint glass disc and two brackets left and right of the ring.
		float r = length(q) * R, ring = 1.42 * R;
		float glass = saturate(ring + 4 - r) * 0.10;
		float bracket = stroke(abs(r - (ring + 0.30 * R)), 1.6, 1) * step(0.55, abs(q.x) / max(length(q), 1e-4));
		float a = saturate(body.x + 0.55 * bracket);
		float4 drawn = float4(ink * a, a) + float4(ink * glass, glass) * (1 - a);
		colour += drawn * (1 - colour.a);
	} else {
		// The teal over its dark backing; the bubble lies over Cuppy.
		colour += float4(TEAL * body.x, body.x + body.y * (1 - body.x)) * (1 - colour.a);
	}
	if (colour.a <= 0.003)
		discard;
	if (body.x > 0.5 && all(abs(q) < 1))
		Seen[uint2(0, 0)] = 1;
	return colour;  // premultiplied (blend = ADD ONE INV_SRC_ALPHA)
}
