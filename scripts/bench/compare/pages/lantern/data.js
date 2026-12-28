// The festival's rooms, its people and what they said: made up, the same at every start (a small seeded generator).
const people = [['Ada', '#3E6B8A'], ['Bruno', '#7A5A9E'], ['Chloe', '#2F7D62'], ['Dev', '#A8602B'], ['Elif', '#A03F5F'], ['Farid', '#54682B'], ['Greta', '#2E6F7B'], ['Hugo', '#86512F']].map(([name, colour], id) => ({ id, name, colour }))
const rooms = [
  { id: 'general', name: 'General', about: 'Everything the whole team should know', size: 2000 },
  { id: 'stage', name: 'Stage', about: 'Sound, light and who plays when', size: 640 },
  { id: 'quay', name: 'Quay and boats', about: 'Moorings, weather and the last departure', size: 420 },
  { id: 'kitchen', name: 'Kitchen', about: 'The long table, from the order to the washing up', size: 380 },
  { id: 'posters', name: 'Posters', about: 'Prints, colours and where they hang', size: 260 },
]
const said = {
  start: ['Quick check:', 'Good news,', 'For tonight:', 'Before I forget:', 'Heads up,', 'Small change:', 'Done:', 'One question:', 'As agreed,', 'Looking at the plan,'],
  what: ['the lanterns on the north bank', 'the small stage', 'the brass band', 'the long table', 'the second boat', 'the ticket desk', 'the volunteers’ badges', 'the poster by the bridge', 'the power line behind the kitchen', 'the puppets’ van', 'the sound desk', 'the rain cover'],
  how: ['is ready.', 'needs one more pair of hands.', 'arrives at a quarter past four.', 'moved ten metres to the left, away from the trees.', 'can wait until tomorrow morning.', 'is paid and signed.', 'should be checked again before the doors open.', 'looks better than last year.', 'is on the shared list, with a name beside it.', 'took twenty minutes, not an hour.'],
  more: ['', '', '', 'Can someone confirm?', 'I am there until six.', 'I put the details in the folder.', 'Call me if anything looks odd.', 'Thank you all, really.', 'The keys are at the desk.', 'We tried it twice and it holds.', 'If it rains we do the same thing under the arches, and nobody has to carry anything twice.'],
}
const pictures = ['Lanterns at dusk', 'The quay', 'Morning mist', 'Red sails', 'The arches', 'Night boats', 'Hills upstream', 'Low sun', 'Blue hour', 'After the rain', 'The far bank', 'Last light'].map((name, i) => ({ name, file: `pictures/${String(i + 1).padStart(2, '0')}.jpg` }))
const reactions = ['Thanks', 'Yes', 'On it']

function talkOf(room) {
  let seed = [...room.id].reduce((s, c) => (s * 31 + c.charCodeAt()) >>> 0, 7)
  const any = n => (seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0, Math.floor(seed / 4294967296 * n)), one = list => list[any(list.length)]
  const list = []; let minutes = 0
  for (let id = 0; id < room.size; id++) {
    minutes += 1 + any(9)
    list.push({ id, who: any(people.length), minutes, text: [one(said.start), one(said.what), one(said.how), one(said.more)].join(' ').trim(), picture: any(60) === 0 ? any(pictures.length) : -1, marks: reactions.map(() => any(7) === 0 ? 1 + any(5) : 0), mine: [false, false, false] })
  }
  return list
}
