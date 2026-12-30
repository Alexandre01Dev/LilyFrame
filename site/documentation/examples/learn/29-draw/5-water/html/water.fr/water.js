// Un triangle, si grand qu’il couvre la fenêtre.
const PLACES = `#version 300 es
void main() {
  float x = gl_VertexID == 1 ? 3.0 : -1.0;
  float y = gl_VertexID == 2 ? 3.0 : -1.0;
  gl_Position = vec4(x, y, 0, 1);
}`;

// La couleur d’un point. La carte la demande pour chacun.
const COLOURS = `#version 300 es
precision highp float;
uniform vec2 size;
uniform vec2 stone;
uniform float age;
out vec4 colour;
void main() {
  vec2 here = gl_FragCoord.xy / size.y;
  float far = distance(here, stone) - age * 0.4;
  float ring = sin(far * 70.0) * exp(-abs(far) * 12.0)
    * exp(-age * 0.9);
  float calm = sin(here.x * 7.0 + sin(here.y * 9.0))
    * sin(here.y * 6.0 + sin(here.x * 5.0));
  vec3 water = mix(vec3(0.02, 0.22, 0.34),
    vec3(0.10, 0.55, 0.60), here.y + calm * 0.12);
  colour = vec4(water + ring * 0.4, 1);
}`;

const canvas = document.querySelector("canvas");
const gl = canvas.getContext("webgl2");
if (gl) {
  drawWater(gl);
} else {
  const message = document.createElement("p");
  message.textContent = document.documentElement.lang === "fr"
    ? "WebGL 2 est indisponible. Essayez un autre navigateur."
    : "WebGL 2 is unavailable. Try another browser.";
  canvas.replaceWith(message);
}

function drawWater(gl) {
  // Donne les deux programmes à la carte.
  const program = gl.createProgram();
  for (const [kind, text] of [[gl.VERTEX_SHADER, PLACES],
    [gl.FRAGMENT_SHADER, COLOURS]]) {
    const part = gl.createShader(kind);
    gl.shaderSource(part, text);
    gl.compileShader(part);
    gl.attachShader(program, part);
  }
  gl.linkProgram(program);
  gl.useProgram(program);
  const place = (name) => gl.getUniformLocation(program, name);
  const [size, stone, age] = ["size", "stone", "age"].map(place);
  let x = 0.8, y = 0.5, thrown = -1;

  // Le rond grandit quatre secondes, puis l’eau se repose.
  function turn(now) {
    if (thrown < 0) thrown = now;
    const seconds = (now - thrown) / 1000;
    gl.viewport(0, 0, canvas.width, canvas.height);
    gl.uniform2f(size, canvas.width, canvas.height);
    gl.uniform2f(stone, x, y);
    gl.uniform1f(age, seconds);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    if (seconds < 4) requestAnimationFrame(turn);
  }
  new ResizeObserver(() => {
    canvas.width = canvas.clientWidth * devicePixelRatio;
    canvas.height = canvas.clientHeight * devicePixelRatio;
    requestAnimationFrame(turn);
  }).observe(canvas);
  canvas.addEventListener("click", (e) => {
    x = e.clientX / canvas.clientHeight;
    y = 1 - e.clientY / canvas.clientHeight;
    thrown = -1;
    requestAnimationFrame(turn);
  });
}
