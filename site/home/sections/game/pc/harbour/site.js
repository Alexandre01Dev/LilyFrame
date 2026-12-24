// The game's side of the harbour's site. Several screens show the site (the old computer, the telephone, the laptop); all are given the same values,
// and what one does on one of them shows on the others, on the HUD and in the game.
//
//   const harbour = site(t.game)                              the words of the game (strings.js)
//   play = new Play(world, harbour.over(hud), t.game)         the game tells the HUD as before, and the site hears what concerns it
//   harbour.play = play
//   harbour.show(frame)                                       a frame with harbour.html in it: from now on it lives with the others
const WHO = ['nour', 'basile', 'ines', 'theo', 'mint'], FROM_GAME = ['ground', 'lamps', 'boats', 'place', 'tide']

export function site(t) {
  const pages = new Set(), known = { said: {}, sought: -1, open: null, day: 0, turned: 0 }, told = new Set(); let hud = null, asked = 0
  const set = (name, value) => { known[name] = value; for (const page of pages) page.set(name, value); for (const f of told) f(name, value) }
  const me = {
    play: null, known, set,
    /** What the game talks to: its HUD, and the site behind it. */
    over(page) { hud = page; return { set(name, value) { hud.set(name, value); if (FROM_GAME.includes(name)) set(name, value) }, call(name, ...all) { if (name === 'clear') { set('said', {}); set('sought', -1); set('open', null) } return hud.call(name, ...all) } } },
    /** A frame that shows the site. It may still be loading. */
    async show(frame) { while (!frame.contentWindow?.program) await new Promise((r) => { frame.addEventListener('load', r, { once: true }); setTimeout(r, 300) }); me.add(frame.contentWindow.program); return frame.contentWindow.program },
    add(page) { pages.add(page); for (const name in known) page.set(name, known[name]); page.define('share', set); page.define('call', me.call); page.define('seek', me.seek) },
    remove(page) { pages.delete(page) },
    /** Tells `f(name, value)` each time something of the site changes: a screen painted from the page has to be painted again. */
    hear(f) { told.add(f); return () => told.delete(f) },

    /** One calls a friend: a moment later the answer is on the site and in the HUD, and the lamp they look for shows on the map. */
    call(who) {
      const { play } = me, i = WHO.indexOf(who), words = t.calls[who]; if (!play || play.over || play.lit.includes(i) || play.time - (me.last ?? -9) < 1.2) return; me.last = play.time; set('open', who)
      play.later(0.8, () => { set('said', { ...known.said, [who]: words }); play.say({ kind: 'message', who, title: t.names[who], text: words }); play.boats[i].called = play.time; play.ring(play.boats[i].x, play.boats[i].z, 1.5) })
    },
    /** One looks for a lamp: it calls on the HUD's map and on every chart, for five seconds. */
    seek(i) { const { play } = me; if (!play || play.lit.includes(i)) return; hud.call('seek', i); clearTimeout(asked); set('sought', -1); set('sought', i); asked = setTimeout(() => set('sought', -1), 5000) },
  }
  return me
}
