// Drawing in the WebGL context of a scene that was there before: `kept(gl, () => renderer.texture(sheet))` puts back all this changes
// there. A scene that sets its own state before each thing it draws does not need it.

const SWITCHES = ['BLEND', 'CULL_FACE', 'DEPTH_TEST', 'SCISSOR_TEST', 'STENCIL_TEST'];
const UNPACKED = ['UNPACK_ALIGNMENT', 'UNPACK_ROW_LENGTH', 'UNPACK_SKIP_ROWS', 'UNPACK_SKIP_PIXELS', 'UNPACK_FLIP_Y_WEBGL', 'UNPACK_PREMULTIPLY_ALPHA_WEBGL'];
const UNITS = 9;

export function kept(gl, work) {
  const now = name => gl.getParameter(gl[name]), all = names => names.map(now);
  const switches = all(SWITCHES), unpacked = all(UNPACKED), pixels = now('PIXEL_UNPACK_BUFFER_BINDING');
  const [program, vertices, drawn, read, view, clear, mask] = all(['CURRENT_PROGRAM', 'VERTEX_ARRAY_BINDING', 'DRAW_FRAMEBUFFER_BINDING', 'READ_FRAMEBUFFER_BINDING', 'VIEWPORT', 'COLOR_CLEAR_VALUE', 'COLOR_WRITEMASK']);
  const blend = all(['BLEND_SRC_RGB', 'BLEND_DST_RGB', 'BLEND_SRC_ALPHA', 'BLEND_DST_ALPHA']), equation = all(['BLEND_EQUATION_RGB', 'BLEND_EQUATION_ALPHA']);
  const active = now('ACTIVE_TEXTURE'), units = Array.from({ length: UNITS }, (_, i) => {
    gl.activeTexture(gl.TEXTURE0 + i);
    const held = all(['TEXTURE_BINDING_2D', 'SAMPLER_BINDING']);
    gl.bindSampler(i, null);
    return held;
  });
  gl.blendEquation(gl.FUNC_ADD);
  gl.colorMask(true, true, true, true);
  gl.bindBuffer(gl.PIXEL_UNPACK_BUFFER, null);
  UNPACKED.forEach((name, i) => gl.pixelStorei(gl[name], i ? 0 : 4));
  try { return work(); } finally {
    units.forEach(([texture, sampler], i) => { gl.activeTexture(gl.TEXTURE0 + i); gl.bindTexture(gl.TEXTURE_2D, texture); gl.bindSampler(i, sampler); });
    gl.activeTexture(active);
    UNPACKED.forEach((name, i) => gl.pixelStorei(gl[name], unpacked[i]));
    gl.bindBuffer(gl.PIXEL_UNPACK_BUFFER, pixels);
    gl.colorMask(...mask);
    gl.clearColor(...clear);
    gl.blendFuncSeparate(...blend);
    gl.blendEquationSeparate(...equation);
    SWITCHES.forEach((name, i) => switches[i] ? gl.enable(gl[name]) : gl.disable(gl[name]));
    gl.viewport(...view);
    gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, drawn);
    gl.bindFramebuffer(gl.READ_FRAMEBUFFER, read);
    gl.bindVertexArray(vertices);
    gl.useProgram(program);
  }
}
