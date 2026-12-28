// The first message is enough for the game to run. The same light pass
// then fills the vertex colours without taking time from the scrolling page.
import { build } from './world.js'
import { things } from './signs.js'

const steps = build({ things })
let step
do { step = steps.next() } while (!step.done)
const { high, lighten, ...world } = step.value
// Keep the vertex data and heights here until the light pass has used them.
self.postMessage(world, [world.mesh.index.buffer])
for (const _ of lighten()) { /* run the original generator to completion */ }
self.postMessage(world.mesh.data, [world.mesh.data])
