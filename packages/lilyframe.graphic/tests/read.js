// Reads each canvas of the page back and compares a few points with what they should be, then takes the shared WebGL
// context away and gives it back, and reads them again. An expression: a browser evaluates it in the page.
(async () => {
  const wait = ms => new Promise(ok => setTimeout(ok, ms));
  // Points as parts of the width and the height, from the top left, and their color.
  const wanted = {
    fill: [[.5, .5, 255, 0, 0]],
    place: [[.02, .02, 4, 3, 0], [.98, .02, 251, 3, 0], [.02, .98, 4, 252, 0]],
    pixels: [[.05, .05, 255, 0, 0], [.95, .05, 0, 255, 0], [.05, .95, 0, 0, 255], [.95, .95, 255, 255, 255]],
    'no-image': [[.5, .5, 255, 255, 255]],
    target: [[.02, .02, 4, 3, 0], [.98, .02, 251, 3, 0], [.02, .98, 4, 252, 0]],
    square: [[.02, .02, 8, 247, 0], [.98, .02, 247, 247, 0], [.02, .98, 8, 8, 0]],
    effect: [[.02, .02, 0, 3, 4], [.98, .02, 0, 3, 251], [.02, .98, 0, 252, 4]],
    'two-effects': [[.5, .5, 64, 64, 64]],
    instances: [[.25, .25, 255, 255, 255], [.75, .75, 255, 255, 255], [.5, .5, 0, 0, 0]],
    over: [[.5, .5, 255, 128, 128]],
    add: [[.5, .5, 255, 255, 255]],
    apart: [[.05, .05, 255, 128, 128], [.95, .05, 192, 255, 128], [.05, .95, 192, 128, 255], [.95, .95, 255, 255, 255]],
    together: [[.05, .05, 255, 128, 128], [.95, .05, 192, 255, 128], [.05, .95, 192, 128, 255], [.95, .95, 255, 255, 255]],
    'by-hand': [[.5, .5, 51, 102, 204]],
  };
  let good = 0, all = 0; const said = [];
  const check = (name, ok, more = '') => { all += 1; if (ok) good += 1; else said.push(`FAIL ${name} ${more}`); };
  const read = when => {
    for (const [name, points] of Object.entries(wanted)) {
      const from = document.getElementById(name), copy = document.createElement('canvas');
      if (!from) { check(`${name} ${when}`, false, 'no such canvas'); continue; }
      copy.width = from.width; copy.height = from.height;
      const flat = copy.getContext('2d', { willReadFrequently: true }); flat.drawImage(from, 0, 0);
      const wrong = points.filter(([x, y, ...color]) => {
        const got = flat.getImageData(Math.floor(x * from.width), Math.floor(y * from.height), 1, 1).data;
        return color.some((c, i) => Math.abs(c - got[i]) > 6);
      }).map(([x, y]) => `${x},${y}: ${flat.getImageData(Math.floor(x * from.width), Math.floor(y * from.height), 1, 1).data.slice(0, 4).join(' ')}`);
      check(`${name} ${when}`, wrong.length === 0, `${from.width}x${from.height} ${wrong.join(' | ')}`);
    }
  };
  read('');
  check('own', document.getElementById('own')?.dataset.pixel === '255 0 0', document.getElementById('own')?.dataset.pixel);
  if (globalThis.sharedContext) {
    const lose = sharedContext.getExtension('WEBGL_lose_context');
    lose.loseContext(); await wait(100); lose.restoreContext(); await wait(600);
    check('the context came back', !sharedContext.isContextLost());
    read('after the context was lost');
    const left = sharedContext.getError();
    check('no error of WebGL', left === 0, left);
  }
  return [...said, `${good} of ${all} checks passed`].join('\n');
})()
