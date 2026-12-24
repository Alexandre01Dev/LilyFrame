// water.js: the pond's water under the two windows, in one WebGL picture. The formula is the home page's (accueil/eau.js): long
// waves that grow towards us, and twelve looks along the wave for each point of the reflection.
const VERT = `#version 300 es
in vec2 p; void main() { gl_Position = vec4(p, 0., 1.); }`;
const FRAG = `#version 300 es
precision highp float; out vec4 colour;
uniform sampler2D mirror;   // what stands above, upside down, as on perfectly still water
uniform vec2 size;          // the picture, in CSS pixels
uniform float time, dots;   // seconds; dots for a pixel
uniform vec4 rings[8];      // place, birth, strength
float h(vec2 p) { p = fract(p * vec2(123.34, 456.21)); p += dot(p, p + 45.32); return fract(p.x * p.y); }
float b(vec2 p) { vec2 i = floor(p), f = fract(p); f = f * f * f * (f * (f * 6. - 15.) + 10.); return mix(mix(h(i), h(i + vec2(1, 0)), f.x), mix(h(i + vec2(0, 1)), h(i + vec2(1, 1)), f.x), f.y); }
float swell(vec2 p) { return b(p * vec2(1., 1.7) + vec2(time * .07, time * .19)) + .55 * b(p * vec2(2.3, 4.3) + vec2(-time * .15, time * .27) + 7.) + .28 * b(p * vec2(4.9, 9.7) + vec2(time * .21, -time * .38) + 19.); }
void main() {
  vec2 px = vec2(gl_FragCoord.x / dots, size.y - gl_FragCoord.y / dots);
  float d = px.y / 430., z = 1. / (d * .92 + .085); vec2 w = vec2((px.x - size.x * .5) * z / 390., z * 2.9);
  float e = .07, n = swell(w); vec2 g = vec2(swell(w + vec2(e, 0.)) - n, swell(w + vec2(0., e)) - n) / e; g /= 1. + z * .16;
  float shine = 0.;
  for (int i = 0; i < 8; i++) {
    float age = time - rings[i].z; if (rings[i].w <= 0. || age < 0. || age > 5.) continue;
    vec2 q = (px - rings[i].xy) * z / 390.; q.y *= 2.6; float r = length(q) + 1e-4, l = r - age * .34;
    float a = rings[i].w * exp(-l * l * 190.) * exp(-age * .95) * smoothstep(0., .05, r); g += q / r * a * sin(l * 62.) * 5.2; shine += a;
  }
  vec2 o = vec2(g.x * (4. + 38. * d), g.y * (3. + 58. * d)); float reach = 2. + 64. * d, jitter = h(px + fract(time)) - .5; vec4 c = vec4(0.);
  for (int i = 0; i < 12; i++) { float t = (float(i) + .5 + jitter) / 12. - .5; c += textureLod(mirror, (px + o * (1. + t * .9) + vec2(0., t * reach)) / size, clamp(d * 1.6 - .2, 0., 2.)); }
  c /= 12.;
  vec3 halo = textureLod(mirror, (px + o * 1.5) / size, 5.2).rgb;
  float end = size.y / 430., f = .78 * (1. - smoothstep(.04, end, d));
  vec3 deep = vec3(.027, .086, .106), water = mix(vec3(.050, .158, .190), deep, smoothstep(0., end, d));
  vec3 k = water * (1. - c.a * f * .72) + c.rgb * f + halo * (.26 * (1. - smoothstep(.1, end * 1.1, d)));
  k += (halo * 1.6 + vec3(.02, .05, .06)) * pow(max(g.y, 0.), 2.) * .05 + vec3(.30, .50, .54) * shine * .30;
  k = mix(k, deep, smoothstep(.62, 1., px.y / size.y));
  colour = vec4(k + (h(px * 1.7) - .5) / 170., 1.);
}`;

/** The water on `canvas`, or null without WebGL 2. `map` is the 2D context where the reflections are drawn, `q` its dots for a pixel. */
export function water(canvas) {
    const gl = canvas.getContext("webgl2", { alpha: false, antialias: false, powerPreference: "low-power" });
    if (!gl) return null;
    const sheet = document.createElement("canvas"), map = sheet.getContext("2d"), rings = new Float32Array(32);
    let at = {}, next = 0, W = 1, H = 1, q = 0.5, dots = 1, lost = false;
    const start = () => {
        const program = gl.createProgram();
        for (const [type, text] of [[gl.VERTEX_SHADER, VERT], [gl.FRAGMENT_SHADER, FRAG]]) {
            const shader = gl.createShader(type);
            gl.shaderSource(shader, text); gl.compileShader(shader); gl.attachShader(program, shader);
            if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw Error(gl.getShaderInfoLog(shader));
        }
        gl.linkProgram(program); gl.useProgram(program);
        for (const name of ["size", "time", "dots", "rings"]) at[name] = gl.getUniformLocation(program, name);
        gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
        gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
        const p = gl.getAttribLocation(program, "p"); gl.enableVertexAttribArray(p); gl.vertexAttribPointer(p, 2, gl.FLOAT, false, 0, 0);
        gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
        for (const [name, value] of [[gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) gl.texParameteri(gl.TEXTURE_2D, name, value);
        gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
    };
    try { start(); } catch (error) { console.warn("The water stays plain:", error.message); return null; }
    canvas.addEventListener("webglcontextlost", (e) => { e.preventDefault(); lost = true; });
    canvas.addEventListener("webglcontextrestored", () => { lost = false; start(); });
    return {
        map, get q() { return q; },
        size(width, height) {
            W = width; H = height; dots = Math.min(devicePixelRatio || 1, 1.5);
            canvas.width = Math.round(W * dots); canvas.height = Math.round(H * dots);
            q = Math.max(0.5, Math.min(1, 900 / W)); sheet.width = Math.ceil(W * q); sheet.height = Math.ceil(H * q);
        },
        ring(x, y, time, strength) { rings.set([x, y, time, strength], next * 4); next = (next + 1) % 8; },
        /** `fresh`: the map was drawn again since the last picture. */
        draw(time, fresh) {
            if (lost) return;
            gl.viewport(0, 0, canvas.width, canvas.height);
            if (fresh) { gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, sheet); gl.generateMipmap(gl.TEXTURE_2D); }
            gl.uniform2f(at.size, W, H); gl.uniform1f(at.time, time); gl.uniform1f(at.dots, dots); gl.uniform4fv(at.rings, rings);
            gl.drawArrays(gl.TRIANGLES, 0, 3);
        },
    };
}
