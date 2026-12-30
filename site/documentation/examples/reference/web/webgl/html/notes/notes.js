const canvas = document.querySelector("#water");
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
  const still =
    matchMedia("(prefers-reduced-motion: reduce)");

  const vertex = `#version 300 es
  void main() {
    vec2 p = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
    gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
  }`;

  const fragment = `#version 300 es
  precision highp float;
  uniform vec2 size;
  uniform float time;
  out vec4 colour;
  void main() {
    vec2 p = gl_FragCoord.xy / size.y * 6.0;
    for (int i = 1; i < 5; i++) {
      p += 0.6 / float(i) * sin(float(i) * p.yx + time);
    }
    float light = pow(abs(sin(p.x + p.y)), 6.0);
    vec3 deep = vec3(0.02, 0.18, 0.24);
    vec3 bright = vec3(0.55, 0.92, 0.85);
    colour = vec4(mix(deep, bright, light * 0.8), 1.0);
  }`;

  const program = gl.createProgram();
  for (const [type, source] of [
    [gl.VERTEX_SHADER, vertex],
    [gl.FRAGMENT_SHADER, fragment],
  ]) {
    const shader = gl.createShader(type);
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    gl.attachShader(program, shader);
  }
  gl.linkProgram(program);
  gl.useProgram(program);
  const size = gl.getUniformLocation(program, "size");
  const time = gl.getUniformLocation(program, "time");

  function draw(now) {
    canvas.width = canvas.clientWidth;
    canvas.height = canvas.clientHeight;
    gl.viewport(0, 0, canvas.width, canvas.height);
    gl.uniform2f(size, canvas.width, canvas.height);
    gl.uniform1f(time, still.matches ? 2 : now / 2000);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    if (!still.matches) requestAnimationFrame(draw);
  }

  requestAnimationFrame(draw);
}
