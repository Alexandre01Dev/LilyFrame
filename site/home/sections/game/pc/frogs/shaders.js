// The light of the game: night, five lamps, what one carries. And the water, which is the pond's of the first screen, seen from its edge.
const NOISE = `
float h(vec2 p) { p = fract(p * vec2(123.34, 456.21)); p += dot(p, p + 45.32); return fract(p.x * p.y); }
float b(vec2 p) { vec2 i = floor(p), f = fract(p); f = f * f * f * (f * (f * 6. - 15.) + 10.); return mix(mix(h(i), h(i + vec2(1, 0)), f.x), mix(h(i + vec2(0, 1)), h(i + vec2(1, 1)), f.x), f.y); }`
/** The sky by direction: the colours of the pond's night, a moon, few stars, the far shore and its lamps. `haze`: the air in front of what is far. */
const SKY = `
const vec3 MOON = vec3(-.2494, .2672, -.9308), ASIDE = vec3(.9659, 0., -.2588);
vec3 haze(vec3 d) { float m = max(dot(normalize(d.xz), vec2(-.2588, -.9659)), 0.); vec3 c = vec3(.047, .142, .167) + vec3(.026, .042, .040) * m * m * m * m * m * m; return c * c * 1.05; }`
const STARS = `
float dotted(vec2 at, vec2 grid, float share, float size) {
  vec2 s = at * grid, k = floor(s); if (h(k + 3.) > share) return 0.;
  return smoothstep(size, size * .25, length((fract(s) - .25 - .5 * vec2(h(k + 11.), h(k + 17.))) / grid)) * (.35 + .65 * h(k + 29.));
}
float hills(float a) { return .012 + .030 * b(vec2(a * 5. + 9., 3.)) + .016 * b(vec2(a * 21., 8.)); } // (behind the start the two ends of the horizon meet)
vec3 night(vec3 d) {
  float t = max(d.y, 0.), a = atan(d.x, -d.z), r = sqrt(max(0., 2. - 2. * dot(d, MOON)));
  vec3 c = mix(mix(vec3(.071, .212, .247), vec3(.039, .137, .169), clamp(t / .22, 0., 1.)), vec3(.022, .076, .098), clamp((t - .22) / .6, 0., 1.));
  c += vec3(.062, .092, .088) * exp(-r * 4.) + vec3(.10, .12, .10) * exp(-r * 19.);
  c += vec3(.75, .92, .95) * .42 * dotted(vec2(a, t), vec2(21., 23.), .13, .0021) * smoothstep(.09, .26, t);
  vec2 m = vec2(dot(d, ASIDE), dot(d, cross(ASIDE, MOON))) / .043; float disc = smoothstep(1.025, .975, length(m)) * step(0., dot(d, MOON));
  float pits = max(max(smoothstep(.235, .19, length(m - vec2(-.35, .29))), smoothstep(.30, .255, length(m - vec2(.32, -.19)))), smoothstep(.17, .125, length(m - vec2(-.29, -.45))));
  c = mix(c, mix(vec3(1., .94, .77), vec3(.94, .84, .62), pits), disc);
  float top = mix(hills(a), hills(a - sign(a) * 6.2832), .5 * smoothstep(2.4, 3.1416, abs(a))), wood = smoothstep(top + .003, top - .003, t);
  c = mix(c, vec3(.020, .070, .083) + vec3(.020, .046, .052) * exp(-t * 60.), wood * .88);
  c += vec3(1., .70, .30) * dotted(vec2(a, t - .004), vec2(15., 90.), .16, .0026) * step(.004, t) * step(t, .0151);
  return c * c * 1.05;
}`
export const SOLID_V = `#version 300 es
precision highp float;
layout(location=0) in vec3 p; layout(location=1) in vec4 c; layout(location=2) in vec4 n; layout(location=3) in vec4 l0; layout(location=4) in vec4 l1; layout(location=5) in vec2 uv;
uniform mat4 VP, M; uniform float Level, Turned, T; uniform vec4 Paint;
out vec3 P, N, C; out vec4 L; out vec3 K; out vec2 U; flat out float G, Q;
void main() {
  vec4 w = M * vec4(p, 1.); float s = l1.y * l1.y;
  w.x += s * .16 * sin(T * .9 + w.x * .5 + w.z * .8); w.z += s * .09 * sin(T * .7 + w.x * .9); w.y += l1.z * Level;
  P = w.xyz; N = mat3(M) * (n.xyz * 2. - 1.); C = c.rgb * c.rgb; L = l0; K = vec3(l1.x, c.a, 0.); U = uv; G = n.w * 255.; Q = l1.w * 255.;
  if (Turned > .5) w.y = 2. * Level - w.y;
  gl_Position = VP * w;
}`
export const SOLID_F = `#version 300 es
precision highp float;
in vec3 P, N, C; in vec4 L; in vec3 K; in vec2 U; flat in float G, Q; out vec4 o;
uniform vec3 Eye, Hand; uniform float Level, Turned, T, Power, Mist; uniform vec4 Lamp[5], Wisp[3], Bow[5], Page[3], Tint[3]; // Page: a lit screen, where and how strong; Tint: its colour, and how soon it fades
${NOISE}${SKY}
const vec3 WARM = vec3(1., .57, .20);
float soft; // a drawing on paper: some of the light goes round it, and through it
float from(vec3 at, vec3 n, float wide) { vec3 d = at - P; float r = dot(d, d), k = dot(n, d) / sqrt(r); return mix(max(k, 0.) * .86 + .14, .10 + .47 * (k + 1.), soft) / (1. + r * wide); }
// a drawing that stands in the world: its picture, how full it is round a place, and the way its right side goes
uniform sampler2D Cast; uniform vec3 Side;
float full(vec2 p) { return textureLod(Cast, p, 3.).a * .35 + textureLod(Cast, p, 5.2).a * .65; }
// a lit screen: from the world to its picture; half its size, its strength, how far it carries; the edge of its table; its page. And the letters of the keys
uniform mat4 Screen; uniform vec4 Pane; uniform vec3 Sill; uniform sampler2D Shown, Caps;
// the light of a screen: the exact sum over a rectangle, whose foot the table hides from what lies lower; its colour is that of the nearest part of the page
vec3 side(vec3 a, vec3 b) { float x = dot(a, b), y = abs(x), v = (.8543985 + (.4965155 + .0145206 * y) * y) / (3.417594 + (4.1616724 + y) * y); return cross(a, b) * (x > 0. ? v : .5 * inversesqrt(max(1. - x * x, 1e-7)) - v); }
vec3 screen(vec3 n) {
  vec3 p = (Screen * vec4(P, 1.)).xyz; float r = dot(p, p), foot = -Pane.y; if (p.z < .003 || r > 90.) return vec3(0.);
  if (p.y < Sill.y) { float z = p.z - Sill.x - Sill.z * clamp(p.x, -1.1, 1.1); if (z < .001) return vec3(0.); foot = clamp(p.y + (Sill.y - p.y) * p.z / z, -Pane.y, Pane.y); }
  vec3 a = normalize(vec3(-Pane.x, foot, 0.) - p), b = normalize(vec3(Pane.x, foot, 0.) - p), c = normalize(vec3(Pane.xy, 0.) - p), d = normalize(vec3(-Pane.x, Pane.y, 0.) - p), F = side(b, a) + side(c, b) + side(d, c) + side(a, d);
  float l = length(F); vec2 q = clamp(p.xy, -Pane.xy * .9, Pane.xy * .9); r = length(p - vec3(q, 0.)); vec3 hue = textureLod(Shown, vec2(q.x, -q.y) / Pane.xy * .5 + .5, clamp(log2(1. + r / Pane.y * 400.), 4., 7.)).rgb; hue = mix(hue * hue, vec3(dot(hue * hue, vec3(.3, .5, .2))), .5 * smoothstep(.2, 1.2, r));
  return hue * Pane.z * (1. + Pane.w * r * r) / (1. + .12 * r * r) * max(0., (l * l + dot(F, mat3(Screen) * n)) / (l + 1.)) * smoothstep(9.5, 6., r);
}
void main() {
  if (Turned > .5 && P.y < Level - .02) discard;
  vec3 n = normalize(N), dir = P - Eye; int id = int(G + .5), skin = int(Q + .5); vec3 col = C; float cover = 1., far = length(dir), fine = smoothstep(26., 7., far);
  soft = skin == 5 || skin == 6 ? 1. : 0.;
  // a drawing: flat, but its edges bend away, so that a lamp lights it from its own side
  if (skin == 6) {
    vec4 ink = texture(Cast, U, -.6); cover = clamp((ink.a - .5) / max(fwidth(ink.a), .02) + .5, 0., 1.); if (cover < .04 || (Turned > .5 && ink.a < .5)) discard; col = ink.rgb / max(ink.a, .02); col *= col;
    vec2 e = vec2(.018, .0231), slope = vec2(full(U + vec2(e.x, 0.)) - full(U - vec2(e.x, 0.)), full(U + vec2(0., e.y)) - full(U - vec2(0., e.y))); n = normalize(n - (Side * slope.x - vec3(0., slope.y, 0.)) * 3.6);
  }
  // a thin groove between the cubes
  if (skin < 5 && U.x + U.y > 0.) { vec2 f = min(fract(U), 1. - fract(U)), w = fwidth(U) + 1e-5; f = smoothstep(vec2(0.), w + .022, f + w * .4); col *= mix(.74, 1., min(f.x, f.y)); }
  // the skins: small squares in the grass, a bank with a lighter edge, a crate with its frame
  if (skin == 1) col *= mix(1., .86 + .26 * h(floor(P.xz * 6.) + 5.), fine);
  if (skin == 2) { float down = 8. - U.y, e = fwidth(U.y) + 1e-4, lip = smoothstep(.13 + e, .13 - e, down); col = mix(col * vec3(.40, .54, .72) * mix(1., .86 + .26 * h(floor(vec2((P.x + P.z) * 6., P.y * 6.)) + 9.), fine), col * 1.18, lip); }
  if (skin == 3) { vec2 f = abs(fract(U) - .5), w = fwidth(U) + 1e-4; float frame = smoothstep(.335 - w.x, .335 + w.x, f.x) + smoothstep(.335 - w.y, .335 + w.y, f.y); col *= mix(.72, 1.06, min(frame, 1.)); }
  if (skin == 4) col = mix(col, dot(C, vec3(1.)) > .9 ? vec3(.045) : vec3(.55), texture(Caps, U).r * .92);
  vec3 lit = vec3(.105, .20, .235) * (.62 + .38 * n.y) + vec3(.070, .140, .170) * max(dot(n, vec3(-.26, .66, -.70)), 0.);
  lit *= 1. + .55 * soft; // (in the night one still sees a drawing's colours)
  float seen[5]; seen[0] = L.x; seen[1] = L.y; seen[2] = L.z; seen[3] = L.w; seen[4] = K.x;
  for (int i = 0; i < 5; i++) if (Lamp[i].w > 0. && seen[i] > 0.) { float r = distance(Lamp[i].xyz, P); lit += WARM * 4.3 * Lamp[i].w * seen[i] * from(Lamp[i].xyz, n, .16) * smoothstep(15., 7., r); }
  lit += WARM * Power * from(Hand, n, .30);
  for (int i = 0; i < 3; i++) if (Wisp[i].w > 0.) lit += vec3(.35, .80, 1.) * 1.5 * Wisp[i].w * from(Wisp[i].xyz, n, 1.1);
  for (int i = 0; i < 5; i++) if (Bow[i].w > 0.) lit += WARM * 1.3 * Bow[i].w * from(Bow[i].xyz, n, .7);
  if (Pane.z > 0.) lit += screen(n);
  for (int i = 0; i < 3; i++) if (Page[i].w > 0.) lit += Tint[i].rgb * Page[i].w * from(Page[i].xyz, n, Tint[i].w);
  col *= lit * K.y;
  // a glass with its flame: paler in the middle
  vec3 fire = mix(vec3(2.1, .74, .10), vec3(3.4, 2.1, .72), smoothstep(.62, .05, length((U - vec2(.5, .42)) * vec2(1.2, 1.))));
  if (id >= 1 && id <= 5) col = mix(vec3(.008, .024, .030) + vec3(.10, .15, .16) * lit * .35, fire, Lamp[id - 1].w); if (id == 6 || id == 8) col = fire; if (id == 7) col = vec3(.75, 1.5, 1.75) * (.85 + .25 * n.y + .1 * n.x);
  col = mix(1. - exp(-col * 1.1), haze(dir), 1. - exp(-far * Mist));
  o = vec4(pow(col, vec3(.4545)), Turned > .5 ? 1. : cover);
}`
export const SKY_V = `#version 300 es
out vec2 q; void main() { vec2 p = vec2(gl_VertexID == 1 ? 3. : -1., gl_VertexID == 2 ? 3. : -1.); q = p; gl_Position = vec4(p, .99999, 1.); }`
export const SKY_F = `#version 300 es
precision highp float; in vec2 q; out vec4 o; uniform mat3 Ray; uniform float Turned;
${NOISE}${SKY}${STARS}
void main() { vec3 d = normalize(Ray * vec3(q, 1.)); if (Turned > .5) d.y = -d.y; o = vec4(pow(night(d), vec3(.4545)) + (h(gl_FragCoord.xy * 1.7) - .5) / 200., 1.); }`
export const WATER_V = `#version 300 es
uniform mat4 VP; uniform float Level; uniform vec3 Eye; out vec3 P;
void main() { vec2 p = vec2(gl_VertexID % 2, gl_VertexID / 2) * 2. - 1.; P = vec3(Eye.x + p.x * 260., Level, Eye.z + p.y * 260.); gl_Position = VP * vec4(P, 1.); }`
export const WATER_F = `#version 300 es
precision highp float; in vec3 P; out vec4 o;
uniform sampler2D Mirror, Ground; uniform vec2 Res, Map; uniform vec3 Eye; uniform float T, Level, Calm, Mist; uniform vec4 Ring[10];
${NOISE}${SKY}
float swell(vec2 p) { return b(p * vec2(1., 1.2) + vec2(T * .10, T * .16)) + .55 * b(p * vec2(2.3, 2.7) + vec2(-T * .17, T * .22) + 7.) + .28 * b(p * vec2(5.1, 5.7) + vec2(T * .24, -T * .31) + 19.); }
void main() {
  vec3 to = P - Eye; float dist = length(to); to /= dist;
  vec2 w = P.xz * .62; float e = .07, s = swell(w), cr = 0.; vec2 g = vec2(swell(w + vec2(e, 0.)) - s, swell(w + vec2(0., e)) - s) / e; g /= 1. + dist * .035;
  for (int i = 0; i < 10; i++) { float a = T - Ring[i].z; if (Ring[i].w <= 0. || a < 0. || a > 5.) continue; vec2 v = P.xz - Ring[i].xy; float r = length(v) + 1e-4, l = r - a * .95, A = Ring[i].w * exp(-l * l * 26.) * exp(-a * .95) * smoothstep(0., .12, r); g += v / r * A * sin(l * 21.) * 2.2; cr += A; }
  // the slope along the eye moves the picture up and down, the slope across moves it aside
  vec2 f = normalize(to.xz), uv = gl_FragCoord.xy / Res; float near = 1. / (1. + dist * .11), along = dot(g, f), across = dot(g, vec2(-f.y, f.x));
  vec2 off = vec2(across * .020, along * .058) * (.35 + near); float tall = .008 + .075 * near, j = h(gl_FragCoord.xy + fract(T)) - .5; vec3 c = vec3(0.);
  for (int i = 0; i < 8; i++) { float t = (float(i) + .5 + j) / 8. - .5; vec3 k = textureLod(Mirror, uv + off * (1. + t * .9) + vec2(0., t * tall), 1.).rgb; c += k * k; } c /= 8.;
  vec3 halo = textureLod(Mirror, uv + off * 1.5, 5.).rgb; halo *= halo;
  float flat_ = 1. - clamp(-to.y, 0., 1.), back = .16 + .74 * flat_ * flat_ * flat_;
  vec3 deep = mix(vec3(.0030, .0125, .0165), vec3(.0012, .0060, .0086), smoothstep(0., .7, -to.y)), col = deep + c * back + halo * .16;
  col += (halo * 1.4 + vec3(.004, .012, .015)) * pow(max(along, 0.), 2.) * .10 + vec3(.05, .13, .15) * cr * .35;
  // near a shore the ground is seen through, and a thin line of light follows its edge
  float under = Level - (texture(Ground, P.xz / Map).r * 5. - 2.), alpha = mix(.30, 1., smoothstep(.0, .75, under)), line = smoothstep(.62, .40, under) * smoothstep(.06, .30, under);
  col += vec3(.05, .12, .13) * line * (.35 + .65 * b(P.xz * 3. + vec2(T * .3, -T * .2)));
  col = mix(col, haze(to), 1. - exp(-dist * Mist));
  o = vec4(pow(col, vec3(.4545)) + (h(gl_FragCoord.xy * 1.7) - .5) / 190., alpha);
}`
/** The air around a flame: a soft round of light turned to the eye. */
export const GLOW_V = `#version 300 es
layout(location=0) in vec4 at; layout(location=1) in vec4 tint; uniform mat4 VP; uniform vec3 Right, Up; uniform float Turned, Level; out vec2 q; out vec3 C;
void main() { vec2 p = vec2(gl_VertexID % 2, gl_VertexID / 2) * 2. - 1.; vec3 w = at.xyz; vec3 u = Up; if (Turned > .5) { w.y = 2. * Level - w.y; u.y = -u.y; } q = p; C = tint.rgb * tint.a; gl_Position = VP * vec4(w + (Right * p.x + u * p.y) * at.w, 1.); }`
export const GLOW_F = `#version 300 es
precision highp float; in vec2 q; in vec3 C; out vec4 o; void main() { float r = dot(q, q); if (r > 1.) discard; float k = 1. - r; o = vec4(C * (k * k * k * .55 + .5 * exp(-r * 22.)), 0.); }`
/** The glass under the pieces of the page. The picture is first made four times smaller, then soft, aside and up. */
export const SMALL_F = `#version 300 es
precision highp float; in vec2 q; out vec4 o; uniform sampler2D From; uniform vec2 Step;
void main() { vec2 at = q * .5 + .5; o = vec4((texture(From, at + Step).rgb + texture(From, at - Step).rgb + texture(From, at + vec2(Step.x, -Step.y)).rgb + texture(From, at + vec2(-Step.x, Step.y)).rgb) * .25, 1.); }`
export const SOFT_F = `#version 300 es
precision highp float; in vec2 q; out vec4 o; uniform sampler2D From; uniform vec2 Step;
void main() { vec2 at = q * .5 + .5; vec3 c = vec3(0.); float all = 0.; for (int i = -6; i <= 6; i++) { float x = float(i) * .42, k = exp(-x * x * .5); c += texture(From, at + Step * x).rgb * k; all += k; } o = vec4(c / all, 1.); }`
/** One piece: `At` brings a place on it, in pixels of the page, to a place on the picture. */
export const GLASS_V = `#version 300 es
uniform mat3 At; uniform vec2 Size, Box; out vec2 P;
void main() { P = vec2(gl_VertexID % 2, gl_VertexID / 2) * (Size + 2.) - 1.; vec3 s = At * vec3(P, 1.); gl_Position = vec4((s.xy / Box * 2. - s.z) * vec2(1., -1.), 0., s.z); }`
export const GLASS_F = `#version 300 es
precision highp float; in vec2 P; out vec4 o;
uniform sampler2D Sharp, Soft; uniform vec2 Size, Res; uniform vec4 Round; uniform float Rim, Shown, Bright, Hues; uniform int Flames; uniform vec4 Flame[16]; uniform vec3 Hue[16];
/** How far outside the shape one is; its corners are each as round as the page says. */
float shape(vec2 p) { vec2 c = p - Size * .5; float r = c.y < 0. ? (c.x < 0. ? Round.x : Round.y) : (c.x < 0. ? Round.w : Round.z); vec2 a = abs(c) - Size * .5 + r; return length(max(a, 0.)) + min(max(a.x, a.y), 0.) - r; }
void main() {
  float d = shape(P); vec2 g = vec2(dFdx(d), dFdy(d)); float one = max(length(g), 1e-4), cover = clamp(.5 - d / one, 0., 1.); if (cover <= 0.) discard;
  vec2 n = g / one, here = gl_FragCoord.xy; float e = clamp(1. + d / Rim, 0., 1.);
  // behind the paper the night is soft and paler; in the bare rim it is clear and bent, for the edge of a pane shows what lies further in
  vec3 soft = min(texture(Soft, here / Res).rgb * Bright, 1.); soft = mix(vec3(dot(soft, vec3(.2126, .7152, .0722))), soft, Hues); vec3 bent = texture(Sharp, (here - n * Rim / one * (.6 + 3.2 * e * e)) / Res).rgb, c = mix(soft, bent * 1.08 + .015, smoothstep(0., .3, e));
  // each flame lights the edge on its own side, and a little the one across: one turns, and the light slides along
  vec3 lit = vec3(0.);
  for (int i = 0; i < Flames; i++) { vec2 to = Flame[i].xy - here; float r = length(to) + 1e-3, k = dot(n, to / r), far = Flame[i].z / (1. + r * r / (Flame[i].w * Flame[i].w)); lit += Hue[i] * far * (pow(max(k, 0.), 5.) + .25 * pow(max(-k, 0.), 9.)); }
  c += lit * smoothstep(.0, .5, e) * (.55 + .6 * smoothstep(.45, .85, e));
  o = vec4(min(c, 1.), 1.) * cover * Shown;
}`

/** A sign or a flag: a paper with words on it. `Wave`: how much its free end moves; `Cut`: how much of it is unrolled, from the top. */
export const SIGN_V = `#version 300 es
uniform mat4 VP, M; uniform vec2 Size; uniform float Level, Turned, T, Wave, Cut; out vec2 U; out vec3 P, N;
void main() {
  vec2 q = vec2(float(gl_VertexID / 2) / 14., float(gl_VertexID % 2)); float a = q.x * 6.5 - T * 3.1 + q.y * .5, k = Wave * q.x;
  vec4 w = M * vec4(q * Size, k * sin(a), 1.); N = mat3(M) * vec3(-(Wave * sin(a) + k * 6.5 * cos(a)) / Size.x, 0., 1.); P = w.xyz; U = vec2(q.x, 1. - (1. - q.y) * Cut);
  if (Turned > .5) w.y = 2. * Level - w.y; gl_Position = VP * w;
}`
export const SIGN_F = `#version 300 es
precision highp float; in vec2 U; in vec3 P, N; out vec4 o; uniform sampler2D Words; uniform vec3 Eye, Hand; uniform float Level, Turned, Power, Mist; uniform vec4 Lamp[5];
${SKY}
float from(vec3 at, vec3 n, float wide) { vec3 d = at - P; float r = dot(d, d); return (max(dot(n, d) / sqrt(r), 0.) * .7 + .3) / (1. + r * wide); }
void main() {
  vec4 t = texture(Words, U); float edge = clamp((t.a - .5) / max(fwidth(t.a), 1e-4) + .5, 0., 1.); if (edge < (Turned > .5 ? .5 : .02) || (Turned > .5 && P.y < Level - .02)) discard;
  vec3 dir = P - Eye, n = normalize(N); if (dot(n, dir) > 0.) n = -n; const vec3 WARM = vec3(1., .57, .20);
  // paper is thin: some of the light of the lamps comes through it, and it is never quite dark
  vec3 lit = vec3(.105, .20, .235) * (.62 + .38 * n.y) + vec3(.07, .14, .17) * max(dot(n, vec3(-.26, .66, -.70)), 0.) + WARM * Power * from(Hand, n, .30);
  for (int i = 0; i < 5; i++) if (Lamp[i].w > 0.) { float r = distance(Lamp[i].xyz, P); lit += WARM * 2.4 * Lamp[i].w * from(Lamp[i].xyz, n, .16) * smoothstep(15., 7., r); }
  lit = max(lit, vec3(.62, .60, .54) * (.86 + .14 * dot(n, normalize(-dir))));
  vec3 col = pow(t.rgb / max(t.a, .01), vec3(2.2)) * lit; col = mix(1. - exp(-col * 1.25), haze(dir), 1. - exp(-length(dir) * Mist)); o = vec4(pow(col, vec3(.4545)), edge);
}`
