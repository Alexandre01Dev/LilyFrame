// The flags of the international code of signals, one square for each letter: flags('Heron') gives five drawings.
const [W, B, R, Y, K] = ['#fff', '#1F4F9C', '#D2362E', '#F4C430', '#1C2A30'], fill = (c, d) => `<path fill="${c}" d="${d}"/>`, all = c => fill(c, 'M0 0h12v12H0z')
const columns = (...c) => c.map((x, i) => fill(x, `M${i * 12 / c.length} 0h${12 / c.length}v12h-${12 / c.length}z`)).join(''), rows = (...c) => c.map((x, i) => fill(x, `M0 ${i * 12 / c.length}h12v${12 / c.length}h-12z`)).join('')
const FLAGS = {
  A: fill(W, 'M0 0h6v12H0z') + fill(B, 'M6 0h6L9 6l3 6H6z'), B: fill(R, 'M0 0h12L9 6l3 6H0z'), C: rows(B, W, R, W, B), D: rows(Y, B, B, Y), E: rows(B, R), F: all(W) + fill(R, 'M6 0l6 6-6 6-6-6z'), G: columns(Y, B, Y, B, Y, B), H: columns(W, R),
  I: all(Y) + `<circle cx="6" cy="6" r="2.8" fill="${K}"/>`, J: rows(B, W, B), K: columns(Y, B), L: all(Y) + fill(K, 'M6 0h6v6H6zM0 6h6v6H0z'), M: all(B) + fill(W, 'M0 0h2l4 4 4-4h2v2L8 6l4 4v2h-2L6 8l-4 4H0v-2l4-4-4-4z'),
  N: all(W) + fill(B, 'M0 0h3v3H0zM6 0h3v3H6zM3 3h3v3H3zM9 3h3v3H9zM0 6h3v3H0zM6 6h3v3H6zM3 9h3v3H3zM9 9h3v3H9z'), O: all(Y) + fill(R, 'M0 0h12v12z'), P: all(B) + fill(W, 'M4 4h4v4H4z'), Q: all(Y), R: all(R) + fill(Y, 'M5 0h2v5h5v2H7v5H5V7H0V5h5z'), S: all(W) + fill(B, 'M4 4h4v4H4z'),
  T: columns(R, W, B), U: all(W) + fill(R, 'M0 0h6v6H0zM6 6h6v6H6z'), V: all(W) + fill(R, 'M0 0h2l4 4 4-4h2v2L8 6l4 4v2h-2L6 8l-4 4H0v-2l4-4-4-4z'), W: all(B) + fill(W, 'M2.400 2.400h7.200v7.200H2.400z') + fill(R, 'M4.500 4.500h3v3h-3z'), X: all(W) + fill(B, 'M5 0h2v5h5v2H7v5H5V7H0V5h5z'),
  Y: all(Y) + fill(R, 'M0 0h2.400L0 2.400zM7.200 0H12L0 12V7.200zM12 4.800v4.800L9.600 12H4.800z'), Z: fill(Y, 'M0 0h12L6 6z') + fill(B, 'M12 0v12L6 6z') + fill(R, 'M0 12h12L6 6z') + fill(K, 'M0 0v12l6-6z'),
}
const flags = name => `<span class="flags" aria-hidden="true">${[...name.toUpperCase()].map(letter => `<svg viewBox="0 0 12 12">${FLAGS[letter] ?? ''}</svg>`).join('')}</span>`
