// The shaders that draw the engine's list: the arithmetic of LilyFrame's own shader (the same distances to an edge, the same
// coverage, the same blurs), written for WebGL 2. The quads, clips, matrices and shapes are textures of whole numbers, as the
// module made them: each vertex reads its own there. A position is in device pixels of the document until `uProject`, which
// is flat, or any view in space.

/** The kinds of the list's items (lilyframe-host/src/draw.rs). In an item's first word, over its kind: how high it stands (relief.js). */
export const ITEM = { Rect: 0, Ring: 1, Image: 2, Glyph: 3, Begin: 4, End: 5, Mask: 6, Backdrop: 7, Shape: 8 };
export const ROW = 1024;                   // texels in a row of the textures that hold the list
export const SHAPE_WORDS = 33;
/** Over a shape's sides and their styles (12 bits): cut by an ellipse, filled with a picture, drawn larger than it is. */
const CUT = 1 << 12, PICTURE = 1 << 13, GROWN = 1 << 14;

const COMMON = `#version 300 es
precision highp float; precision highp int; precision highp sampler2D; precision highp usampler2D;
uniform mat4 uProject;     // from the document's device pixels, and a height over it, to the target
uniform float uStep;       // what one step of height is, in device pixels
`;
const EDGES = `
float sdRound(vec2 p, vec2 h, float r) {
  vec2 q = abs(p) - h + r;
  return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}
float sdEllipse(vec2 k, vec2 r) {
  if (r.x == r.y) return length(k) - r.x;
  vec2 n = k / r, g = 2.0 * k / (r * r);
  return (dot(n, n) - 1.0) / max(length(g), 1e-6);
}
float sdCorners(vec2 p, vec2 h, vec4 rx, vec4 ry) {
  vec2 d = abs(p) - h;
  float dist = length(max(d, 0.0)) + min(max(d.x, d.y), 0.0);
  for (int c = 0; c < 4; c++) {
    vec2 r = vec2(rx[c], ry[c]);
    vec2 side = vec2(c == 1 || c == 2 ? 1.0 : -1.0, c >= 2 ? 1.0 : -1.0);
    if (r.x > 0.0 && r.y > 0.0) {
      vec2 k = p * side - (h - r);
      if (k.x > 0.0 && k.y > 0.0) dist = max(dist, sdEllipse(k, r));
    }
  }
  return dist;
}
float cover(float d, float unit) { return clamp(0.5 - d / unit, 0.0, 1.0); }
// What a pixel of the target is worth on the way out of a box: seen from the side, not the same across and along.
float unitOf(vec2 p, vec2 h, float r, vec2 perPixel) {
  vec2 q = abs(p) - h + r, n = q.x > 0.0 && q.y > 0.0 ? normalize(q) : q.x > q.y ? vec2(1.0, 0.0) : vec2(0.0, 1.0);
  return max(length(n * perPixel), 1e-6);
}
`;

export const QUAD_VERTEX = COMMON + `
uniform usampler2D uItems, uClips, uRounds, uMatrices, uShapes;
uniform float uScale;      // device pixels in a pixel of the page
uniform int uFirst, uLifted;
out vec2 vAt; out vec2 vLocal; out vec2 vUV;
flat out int vKind; flat out int vBits; flat out int vRow;
flat out vec4 vColor, vBox, vA, vB, vC, vD, vUVBox, vClip, vRound, vCorners;
uvec4 at(usampler2D t, int i) { return texelFetch(t, ivec2(i & ${ROW - 1}, i / ${ROW}), 0); }
float word(usampler2D t, int i) { return uintBitsToFloat(at(t, i).x); }
vec4 words(usampler2D t, int i) { return vec4(word(t, i), word(t, i + 1), word(t, i + 2), word(t, i + 3)); }
void main() {
  int i = (uFirst + gl_InstanceID) * 4;
  uvec4 a = at(uItems, i), b = at(uItems, i + 1), c = at(uItems, i + 2), d = at(uItems, i + 3);
  int kind = int(a.x & 255u), clip = int(d.z), matrix = int(d.w);
  vec4 rect = vec4(uintBitsToFloat(a.zw), uintBitsToFloat(b.xy));
  vec4 uv = vec4(uintBitsToFloat(b.zw), uintBitsToFloat(c.xy));
  vec2 lo = rect.xy * uScale, hi = (rect.xy + rect.zw) * uScale, centre = (lo + hi) * 0.5, whole = hi - lo;
  vKind = kind;
  vBits = 0;
  uvec4 rgba = (a.yyyy >> uvec4(24u, 16u, 8u, 0u)) & 255u;
  vColor = vec4(rgba) / 255.0;
  // The table of weights.js for this colour: each part halved and cut to three bits, their luminance cut to three bits.
  uvec3 part = rgba.rgb >> 6u, cut = part << 5u | part << 2u | part >> 1u;
  vRow = int((cut.r * 54u + cut.g * 183u + cut.b * 19u) >> 13u);
  vBox = vec4((hi - lo) * 0.5, uintBitsToFloat(c.z) * uScale, uintBitsToFloat(c.w) * uScale);
  vA = vB = vC = vD = vec4(0.0);
  vUVBox = vec4(min(uv.xy, uv.xy + uv.zw), max(uv.xy, uv.xy + uv.zw));
  float thickness = uintBitsToFloat(d.x);
  if (kind == ${ITEM.Ring}) vC.x = thickness * uScale;
  if (kind == ${ITEM.Shape}) {
    int s = (int(d.y) - 1) * ${SHAPE_WORDS};
    vA = words(uShapes, s) * uScale;
    vB = words(uShapes, s + 4) * uScale;
    vec4 cut = words(uShapes, s + 16), part = words(uShapes, s + 29);
    uint image = at(uShapes, s + 20).x;
    if (image != 0u || cut != vec4(0.0)) {
      // A fill less an ellipse, a texture shown through it (a shadow beside a box's corner).
      vBits = image != 0u ? ${PICTURE} : ${CUT};
      vC = vec4(cut.xy * uScale - centre, cut.zw * uScale);
      vec4 shown = words(uShapes, s + 21), from = words(uShapes, s + 25);
      if (image != 0u && shown.z > 0.0 && shown.w > 0.0) {
        vec2 k = from.zw / (shown.zw * uScale);
        vD = vec4(k, from.xy + (centre - shown.xy * uScale) * k);
      }
    } else {
      vBits = int(thickness + 0.5);
      vC = words(uShapes, s + 8) * uScale;
      vD = words(uShapes, s + 12) * uScale;
    }
    if (part.z > 0.0 && part.w > 0.0 && matrix == 0) {
      lo = max(lo, part.xy * uScale);
      hi = max(min(hi, (part.xy + part.zw) * uScale), lo);
    }
  }
  if (kind == ${ITEM.Glyph} && matrix == 0) {
    // On the pixels it was drawn for: each reads one texel.
    vec2 size = floor(hi - lo + 0.5);
    lo = floor(lo + 0.5);
    hi = lo + size;
    centre = (lo + hi) * 0.5;
    whole = size;
  }
  vec4 m = vec4(1.0, 0.0, 0.0, 1.0);
  vec2 move = vec2(0.0);
  if (matrix != 0) {
    int k = (matrix - 1) * 6;
    m = words(uMatrices, k);
    move = vec2(word(uMatrices, k + 4), word(uMatrices, k + 5)) * uScale;
  }
  if (kind != ${ITEM.Glyph} && (matrix != 0 || uStep != 0.0)) {
    // Turned, or seen in space: its edges cross pixels the quad itself does not reach.
    float grow = 1.5 / max(sqrt(abs(m.x * m.w - m.y * m.z)), 0.05);
    lo -= grow;
    hi += grow;
    vBits |= ${GROWN};
  }
  vec2 corner = vec2(gl_VertexID & 1, gl_VertexID >> 1), p = mix(lo, hi, corner);
  vLocal = p - centre;
  vUV = uv.xy + (whole.x > 0.0 && whole.y > 0.0 ? (vLocal / whole + 0.5) * uv.zw : vec2(0.0));
  p = vec2(m.x * p.x + m.z * p.y, m.y * p.x + m.w * p.y) + move;
  vClip = vec4(-1e9, -1e9, 1e9, 1e9);
  vRound = vCorners = vec4(0.0);
  if (clip >= 0 && clip != uLifted) {
    vec4 r = uintBitsToFloat(at(uClips, clip));
    vClip.xy = floor(clamp(r.xy * uScale, -1e8, 1e8));
    vClip.zw = vClip.xy + ceil(clamp(r.zw * uScale, 0.0, 4e8));
    vec4 radii = uintBitsToFloat(at(uRounds, clip * 2 + 1));
    if (radii != vec4(0.0) && m == vec4(1.0, 0.0, 0.0, 1.0)) {
      vec4 box = uintBitsToFloat(at(uRounds, clip * 2)) * uScale;
      vRound = vec4(box.xy + box.zw * 0.5, box.zw * 0.5);
      vCorners = radii * uScale;
    }
  }
  vAt = p;
  gl_Position = uProject * vec4(p, float(a.x >> 8u) * uStep, 1.0);
}`;

const DASHES = `
// A dashed or dotted border with rounded corners: stroked along its centre line, clockwise from the bottom of its left
// side, its corners quarter ellipses whose lengths the engine measured.
float speed(float across, float along, float phi) {
  float s = sin(phi), c = cos(phi);
  return sqrt(across * across * s * s + along * along * c * c);
}
float quarter(float across, float along, float phi) {
  float h = phi / 8.0, sum = speed(across, along, 0.0) + speed(across, along, phi);
  for (int i = 1; i < 8; i++) sum += ((i & 1) == 1 ? 4.0 : 2.0) * speed(across, along, h * float(i));
  return sum * h / 3.0;
}
const float TURN = 1.5707964;
float share(float across, float along, float phi) {
  if (across <= 0.0 || along <= 0.0) return 0.0;
  if (across == along) return clamp(phi / TURN, 0.0, 1.0);
  return clamp(quarter(across, along, phi) / max(quarter(across, along, TURN), 1e-6), 0.0, 1.0);
}
float angle(float across, float along, float part) {
  if (across == along) return part * TURN;
  float lo = 0.0, hi = TURN;
  for (int i = 0; i < 12; i++) {
    float mid = (lo + hi) * 0.5;
    if (share(across, along, mid) < part) lo = mid; else hi = mid;
  }
  return (lo + hi) * 0.5;
}
float bestGap(float len, float dash, float gap) {
  float fewer = floor(len / (dash + gap)), more = fewer + 1.0;
  float a = fewer > 0.0 ? (len - fewer * dash) / fewer : len, b = (len - more * dash) / more;
  return (b <= 0.0 || abs(a - gap) < abs(b - gap)) ? a : b;
}
struct Line { vec4 rx, ry, box, starts, ends; vec2 c[4]; vec4 arcs; float len; };
Line lineOf(vec2 size, vec4 w, vec4 rx, vec4 ry, vec4 arcs) {
  Line g;
  vec4 hw = floor(w * 0.5 + 0.001);
  g.box = vec4(hw.w, hw.x, size.x - hw.y, size.y - hw.z);
  g.rx = max(rx - vec4(hw.w, hw.y, hw.y, hw.w), 0.0);
  g.ry = max(ry - vec4(hw.x, hw.x, hw.z, hw.z), 0.0);
  g.c[0] = vec2(g.box.x + g.rx.x, g.box.y + g.ry.x);
  g.c[1] = vec2(g.box.z - g.rx.y, g.box.y + g.ry.y);
  g.c[2] = vec2(g.box.z - g.rx.z, g.box.w - g.ry.z);
  g.c[3] = vec2(g.box.x + g.rx.w, g.box.w - g.ry.w);
  g.arcs = arcs;
  // Where each corner starts, then ends: top left, top right, bottom right, bottom left.
  g.starts.x = max(g.c[3].y - g.c[0].y, 0.0);
  g.ends.x = g.starts.x + arcs.x;
  g.starts.y = g.ends.x + max(g.c[1].x - g.c[0].x, 0.0);
  g.ends.y = g.starts.y + arcs.y;
  g.starts.z = g.ends.y + max(g.c[2].y - g.c[1].y, 0.0);
  g.ends.z = g.starts.z + arcs.z;
  g.starts.w = g.ends.z + max(g.c[2].x - g.c[3].x, 0.0);
  g.ends.w = g.starts.w + arcs.w;
  g.len = g.ends.w;
  return g;
}
float along(Line g, int side, vec2 q) {
  int k = q.x < g.c[0].x && q.y < g.c[0].y ? 0 : q.x > g.c[1].x && q.y < g.c[1].y ? 1
        : q.x > g.c[2].x && q.y > g.c[2].y ? 2 : q.x < g.c[3].x && q.y > g.c[3].y ? 3 : -1;
  float s;
  if (k >= 0) {
    vec2 far = max(abs(q - g.c[k]) / max(vec2(g.rx[k], g.ry[k]), 1e-6), 0.0);
    // (Clockwise: from the side's end the corner starts at.)
    bool even = k == 0 || k == 2;
    s = g.starts[k] + g.arcs[k] * share(even ? g.rx[k] : g.ry[k], even ? g.ry[k] : g.rx[k],
                                        even ? atan(far.y, far.x) : atan(far.x, far.y));
  } else if (side == 0) s = g.ends.x + q.x - g.c[0].x;
  else if (side == 1) s = g.ends.y + q.y - g.c[1].y;
  else if (side == 2) s = g.ends.z + g.c[2].x - q.x;
  else s = g.c[3].y - q.y;
  return s - g.len * floor(s / g.len);
}
vec2 pointAt(Line g, float s) {
  for (int k = 0; k < 4; k++) {
    if (s < g.starts[k])
      return k == 0 ? vec2(g.box.x, g.c[3].y - s) : k == 1 ? vec2(g.c[0].x + s - g.ends.x, g.box.y)
           : k == 2 ? vec2(g.box.z, g.c[1].y + s - g.ends.y) : vec2(g.c[2].x - s + g.ends.z, g.box.w);
    if (s < g.ends[k] || k == 3) {
      bool even = k == 0 || k == 2;
      float a = angle(even ? g.rx[k] : g.ry[k], even ? g.ry[k] : g.rx[k], (s - g.starts[k]) / max(g.arcs[k], 1e-6));
      vec2 r = vec2(g.rx[k], g.ry[k]) * (even ? vec2(cos(a), sin(a)) : vec2(sin(a), cos(a)));
      return g.c[k] + r * vec2(k == 1 || k == 2 ? 1.0 : -1.0, k >= 2 ? 1.0 : -1.0);
    }
  }
  return vec2(0.0);
}
float dashes(Line g, int side, int style, float width, vec2 q, float unit) {
  float len = floor(g.len), thick = max(floor(width), 1.0), s = along(g, side, q) - g.ends.x;
  s -= g.len * floor(s / g.len);
  if (style == 2 && width > 3.0) {
    float period = bestGap(len, width, width) + width, k = round(s / period), best = 1e9;
    for (int d = -1; d <= 1; d++) {
      float t = (k + float(d)) * period + g.ends.x;
      best = min(best, length(q - pointAt(g, t - g.len * floor(t / g.len))) - width * 0.5);
    }
    return cover(best, unit);
  }
  float dash = thick, period = 2.0 * thick;
  if (style == 2) {
    if (len <= thick * 2.0) return 1.0;
  } else {
    dash = thick * (thick >= 3.0 ? 2.0 : 3.0);
    if (len <= dash * 2.0) return 1.0;
    period = dash + bestGap(len, dash, thick * (thick >= 3.0 ? 1.0 : 2.0));
  }
  float m = s - period * floor(s / period);
  return cover(m < dash ? -min(m, dash - m) : min(m - dash, period - m), unit);
}
`;

export const QUAD_FRAGMENT = COMMON + `
uniform sampler2D uGlyphs, uImage;
uniform sampler2D uWeights;  // what a text's coverage becomes, a row for each step of its luminance (weights.js)
uniform bool uWeighed;
uniform float uFade;
uniform vec4 uWindow;      // the part of the document that is shown
in vec2 vAt; in vec2 vLocal; in vec2 vUV;
flat in int vKind; flat in int vBits; flat in int vRow;
flat in vec4 vColor, vBox, vA, vB, vC, vD, vUVBox, vClip, vRound, vCorners;
out vec4 color;
` + EDGES + DASHES + `
void main() {
  vec2 perPixel = vec2(length(vec2(dFdx(vLocal.x), dFdy(vLocal.x))), length(vec2(dFdx(vLocal.y), dFdy(vLocal.y))));
  float unit = unitOf(vLocal, vBox.xy, vKind == ${ITEM.Shape} ? 0.0 : vLocal.y > 0.0 ? vBox.w : vBox.z, perPixel);
  vec4 shown = vKind == ${ITEM.Image} ? texture(uImage, clamp(vUV, vUVBox.xy, vUVBox.zw)) : vec4(1.0);
  vec4 inside = vec4(max(vClip.xy, uWindow.xy), min(vClip.zw, uWindow.zw));
  if (vAt.x < inside.x || vAt.y < inside.y || vAt.x >= inside.z || vAt.y >= inside.w) discard;
  float a = 1.0;
  if (vKind == ${ITEM.Glyph}) {
    a = texture(uGlyphs, vUV).r;
    if (uWeighed) a = texelFetch(uWeights, ivec2(int(a * 255.0 + 0.5), vRow), 0).r;
  } else if (vKind == ${ITEM.Image}) {
    if ((vBits & ${GROWN}) != 0) a = cover(sdRound(vLocal, vBox.xy, 0.0), unit);
  } else if (vKind == ${ITEM.Rect}) {
    a = cover(sdRound(vLocal, vBox.xy, vLocal.y > 0.0 ? vBox.w : vBox.z), unit);
  } else if (vKind == ${ITEM.Ring}) {
    float d = sdRound(vLocal, vBox.xy, vBox.z);
    a = cover(d, unit) - cover(d + max(vC.x, 1.0), unit);
  } else {
    a = cover(sdCorners(vLocal, vBox.xy, vA, vB), unit);
    if ((vBits & ${CUT | PICTURE}) != 0) {
      if (vC.z > 0.0 && vC.w > 0.0) a *= 1.0 - cover(sdEllipse(vLocal - vC.xy, vC.zw), unit);
      if ((vBits & ${PICTURE}) != 0) shown = textureLod(uImage, vLocal * vD.xy + vD.zw, 0.0);
    } else if (vC != vec4(0.0)) {
      vec4 w = vC;
      vec2 inside = vBox.xy - vec2(w.w + w.y, w.x + w.z) * 0.5;
      if (inside.x > 0.0 && inside.y > 0.0)
        a = clamp(a - cover(sdCorners(vLocal - vec2(w.w - w.y, w.x - w.z) * 0.5, inside,
                                      max(vA - vec4(w.w, w.y, w.y, w.w), 0.0), max(vB - vec4(w.x, w.x, w.z, w.z), 0.0)), unit), 0.0, 1.0);
      int sides = vBits & 15, styles = (vBits & 4095) >> 4;
      if (a > 0.0 && (sides != 0 || styles != 0)) {
        // The side whose edge is nearest for its width, a corner shared along its diagonal.
        vec4 e = vec4(vLocal.y + vBox.y, vBox.x - vLocal.x, vBox.y - vLocal.y, vLocal.x + vBox.x) / max(w, 1e-6);
        int side = 0;
        float best = 1e9;
        for (int k = 0; k < 4; k++) if (w[k] > 0.0 && e[k] < best) { best = e[k]; side = k; }
        if (sides != 0 && (sides & (1 << side)) == 0) discard;
        int style = (styles >> (2 * side)) & 3;
        if (style == 1 || style == 2) {
          Line g = lineOf(vBox.xy * 2.0, w, vA, vB, vD);
          if (g.len > 0.0) a = min(a, dashes(g, side, style, w[side], vLocal + vBox.xy, unit));
        }
      }
    }
  }
  if (vCorners != vec4(0.0)) a *= cover(sdCorners(vAt - vRound.xy, vRound.zw, vCorners, vCorners), 1.0);
  // (Textures are premultiplied; so is everything written.)
  float alpha = vColor.a * a * uFade;
  if (alpha <= 0.001) discard;
  color = shown * vec4(vColor.rgb, 1.0) * alpha;
}`;

/** One step over whole pictures: laid down, through a colour matrix, blurred, tinted, blended, made smaller or larger. */
export const PASS_VERTEX = COMMON + `
uniform vec4 uQuad;        // where it is drawn, in the document's device pixels
uniform float uHeight;
out vec2 vAt;
void main() {
  vAt = mix(uQuad.xy, uQuad.zw, vec2(gl_VertexID & 1, gl_VertexID >> 1));
  gl_Position = uProject * vec4(vAt, uHeight * uStep, 1.0);
}`;

export const PASS_FRAGMENT = COMMON + `
uniform sampler2D uSource, uUnder;
uniform int uKind;           // 0 as it is, 1 matrix, 2 blur, 3 tint, 4 blend, 5 resampled, 6 plain
uniform vec2 uPlace, uSize;  // the source's lower left corner in the document, and how many of its texels hold its picture
uniform bool uFlat;          // a pixel of the target is a texel of the source
uniform vec4 uTint, uRow0, uRow1, uRow2, uBox, uRx, uRy, uRound, uCorners;
uniform float uAlpha, uSigma, uFactor;
uniform ivec2 uAlong;        // a blur's direction; for a blend, where uUnder's picture starts in the target
uniform bool uMirror;
uniform int uBlend;
in vec2 vAt;
out vec4 color;
` + EDGES + `
vec4 texel(ivec2 p) {
  return p.x < 0 || p.y < 0 || p.x >= int(uSize.x) || p.y >= int(uSize.y) ? vec4(0.0) : texelFetch(uSource, p, 0);
}
float screen(float b, float s) { return b + s - b * s; }
float hard(float b, float s) { return s <= 0.5 ? b * 2.0 * s : screen(b, 2.0 * s - 1.0); }
float soft(float b, float s) {
  float d = b <= 0.25 ? ((16.0 * b - 12.0) * b + 4.0) * b : sqrt(b);
  return s <= 0.5 ? b - (1.0 - 2.0 * s) * b * (1.0 - b) : b + (2.0 * s - 1.0) * (d - b);
}
float channel(int mode, float b, float s) {
  if (mode == 1) return b * s;
  if (mode == 2) return screen(b, s);
  if (mode == 3) return hard(s, b);
  if (mode == 4) return min(b, s);
  if (mode == 5) return max(b, s);
  if (mode == 6) return b == 0.0 ? 0.0 : s >= 1.0 ? 1.0 : min(1.0, b / (1.0 - s));
  if (mode == 7) return b >= 1.0 ? 1.0 : s <= 0.0 ? 0.0 : 1.0 - min(1.0, (1.0 - b) / s);
  if (mode == 8) return hard(b, s);
  if (mode == 9) return soft(b, s);
  if (mode == 10) return abs(b - s);
  if (mode == 11) return b + s - 2.0 * b * s;
  return s;
}
float lum(vec3 c) { return dot(c, vec3(0.3, 0.59, 0.11)); }
vec3 setLum(vec3 c, float l) {
  c += l - lum(c);
  l = lum(c);
  float n = min(min(c.r, c.g), c.b), x = max(max(c.r, c.g), c.b);
  if (n < 0.0) c = l + (c - l) * l / (l - n);
  if (x > 1.0) c = l + (c - l) * (1.0 - l) / (x - l);
  return c;
}
float sat(vec3 c) { return max(max(c.r, c.g), c.b) - min(min(c.r, c.g), c.b); }
vec3 setSat(vec3 c, float s) {
  float n = min(min(c.r, c.g), c.b), x = max(max(c.r, c.g), c.b);
  return x > n ? (c - n) * s / (x - n) : vec3(0.0);
}
vec3 mixed(int mode, vec3 b, vec3 s) {
  if (mode == 12) return setLum(setSat(s, sat(b)), lum(b));
  if (mode == 13) return setLum(setSat(b, sat(s)), lum(b));
  if (mode == 14) return setLum(s, lum(b));
  if (mode == 15) return setLum(b, lum(s));
  return vec3(channel(mode, b.r, s.r), channel(mode, b.g, s.g), channel(mode, b.b, s.b));
}
void main() {
  vec2 from = vec2(vAt.x - uPlace.x, uPlace.y - vAt.y);      // (pictures are kept bottom up)
  ivec2 p = ivec2(floor(from));
  vec4 c;
  if (uKind == 2) {
    int radius = min(int(ceil(3.0 * uSigma)), 48);
    float k = uSigma > 0.0 ? -0.5 / (uSigma * uSigma) : 0.0, total = 0.0;
    ivec2 extent = ivec2(uSize), period = extent * 2;
    c = vec4(0.0);
    for (int i = -radius; i <= radius; i++) {
      ivec2 q = p + uAlong * i;
      if (uMirror) {
        q -= period * ivec2(floor(vec2(q) / vec2(period)));
        if (q.x >= extent.x) q.x = period.x - 1 - q.x;
        if (q.y >= extent.y) q.y = period.y - 1 - q.y;
      }
      float w = exp(k * float(i * i));
      total += w;
      c += w * texel(q);
    }
    c /= total;
  } else if (uKind == 5) {
    vec2 q = gl_FragCoord.xy * uFactor;
    if (uMirror) q = clamp(q, vec2(0.5), uSize - 0.5);
    c = texture(uSource, q / vec2(textureSize(uSource, 0)));
  } else if (uKind == 6) c = vec4(1.0);
  else c = uFlat ? texel(p) : texture(uSource, from / vec2(textureSize(uSource, 0)));
  if (uKind == 1) {
    vec4 x = vec4(c.a > 0.0 ? c.rgb / c.a : vec3(0.0), 1.0);
    c = vec4(clamp(vec3(dot(uRow0, x), dot(uRow1, x), dot(uRow2, x)), 0.0, 1.0) * c.a, c.a);
  }
  if (uTint.a >= 0.0) c = uTint * c.a;
  c *= uAlpha;
  if (uBox.z > 0.0) c *= cover(sdCorners(vAt - uBox.xy, uBox.zw, uRx, uRy), 1.0);
  if (uCorners != vec4(0.0)) c *= cover(sdCorners(vAt - uRound.xy, uRound.zw, uCorners, uCorners), 1.0);
  if (uKind == 4) {
    vec4 b = texelFetch(uUnder, ivec2(gl_FragCoord.xy) - uAlong, 0);
    vec3 cs = c.a > 0.0 ? c.rgb / c.a : vec3(0.0), cb = b.a > 0.0 ? b.rgb / b.a : vec3(0.0);
    c = vec4(c.rgb * (1.0 - b.a) + b.rgb * (1.0 - c.a) + c.a * b.a * clamp(mixed(uBlend, cb, cs), 0.0, 1.0), c.a + b.a * (1.0 - c.a));
  }
  color = c;
}`;
