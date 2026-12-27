// What the scenes of the page share on the graphics card.
const picture = () => new Promise(r => requestAnimationFrame(r))
/** A program, made while the page goes on: the card compiles aside when it can, and one asks at each picture whether it is ready. */
export async function program(gl, vert, frag, before) {
  const P = gl.createProgram(), all = [[gl.VERTEX_SHADER, vert], [gl.FRAGMENT_SHADER, frag]].map(([type, text]) => { const s = gl.createShader(type); gl.shaderSource(s, text); gl.compileShader(s); gl.attachShader(P, s); return s }); before?.(P); gl.linkProgram(P)
  const aside = gl.getExtension('KHR_parallel_shader_compile'); if (aside) for (let i = 0; i < 900 && !gl.isContextLost() && !gl.getProgramParameter(P, aside.COMPLETION_STATUS_KHR); i++) await picture()
  if (!gl.getProgramParameter(P, gl.LINK_STATUS)) throw Error(all.map(s => gl.getShaderInfoLog(s)).join(' ') || 'the card did not answer'); for (const s of all) gl.deleteShader(s); return P
}
/** Gives a context back at once, with all it holds: waiting for the browser to do it is what fills a card up. */
export const free = (gl, canvas) => { gl.getExtension('WEBGL_lose_context')?.loseContext(); canvas.width = canvas.height = 1 }
