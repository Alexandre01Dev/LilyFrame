// Writes ../shapes.js: the outlines of the pizza of page/script/pizza/ (raw.svg, the four toppings) and where its pieces lie. Run it again if that pizza changes.
//   node source/shapes.mjs
import { readFileSync, writeFileSync } from 'node:fs'
const here = new URL('.', import.meta.url), from = name => readFileSync(new URL('../../page/script/pizza/' + name, here), 'utf8')
const paths = [...from('raw.svg').matchAll(/<path fill="(#\w+)" d="([^"]+)"/g)].map(([, fill, d]) => [fill, d.replace(/(\d+\.\d)\d*/g, '$1')])
const [dough, crumb, sauce, pulp, ...cheese] = paths
const places = [...from('pizza.fr.html').matchAll(/<i class="(\w+)" style="--x:([\d.]+)%;--y:([\d.]+)%;--a:(-?\d+)deg/g)].map(([, kind, x, y, a]) => [kind, +x, +y, +a])
const first = name => from(name + '.svg').match(/ d="([^"]+)"/)[1]
writeFileSync(new URL('../shapes.js', here), `// The pizza of the page: outlines in a square of 400, colours, and the places of its pieces in hundredths. Written by source/shapes.mjs.
export const PIZZA = ${JSON.stringify({ dough, crumb, sauce, pulp, cheese }, null, 0)}
export const PLACES = ${JSON.stringify(places)}
export const OUTLINES = ${JSON.stringify({ basil: first('basil'), mushroom: first('mushroom'), pineapple: first('pineapple') })}
`)
console.log(paths.length, 'outlines,', places.length, 'pieces')
