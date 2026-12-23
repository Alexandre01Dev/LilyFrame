// A lazy image (`loading=lazy`) as its page's scripts see it, by when its address and its `loading` are given: nothing of
// it until it is near the window. Every image is far down the page until `near`. Each case is run in a page of its own;
// Chromium gives what the test expects.
({
  parts() {
    const log = [], wait = (ms = 200) => new Promise((r) => setTimeout(r, ms));
    // A picture of one colour, `w` by `h`, by an address of its own.
    const picture = (w, h) => 'data:image/gif;base64,' + btoa(String.fromCharCode(71, 73, 70, 56, 57, 97, w, 0, h, 0, 128, 0, 0, 0, 0, 0, 255, 255, 255, 44, 0, 0, 0, 0, w, 0, h, 0, 0, 2, 2, 68, 1, 0, 59));
    const a = picture(2, 1), b = picture(3, 1), c = picture(4, 1);
    const style = document.createElement('style');
    style.textContent = 'body { height: 30000px } img { position: absolute; top: 20000px } img[data-near] { top: 0 }';
    document.head.append(style);
    const heard = (i, name) => { for (const kind of ['load', 'error']) i.addEventListener(kind, () => log.push(`${name}: ${kind}`)); return i; };
    const say = (what, i) => log.push(`${what}: ${i.complete ? 'complete' : 'waits'} ${i.naturalWidth}x${i.naturalHeight} at ${{ [a]: 'a', [b]: 'b', [c]: 'c', '': 'none' }[i.currentSrc] ?? 'another'}, ${i.loading === 'lazy' ? 'lazy' : 'not lazy'}`);
    const near = (i) => { i.setAttribute('data-near', ''); return wait(); };
    const lazy = (src) => { const i = document.createElement('img'); i.loading = 'lazy'; if (src !== undefined) i.setAttribute('src', src); return i; };
    const decoded = (i, name) => i.decode().then(() => log.push(`${name}: decoded`), (e) => log.push(`${name}: ${e.name}`));
    return { log, wait, picture, a, b, c, heard, say, near, lazy, decoded };
  },
  cases: {
    async near_the_window({ wait, a, heard, say, near, lazy, decoded }) {
      const i = heard(lazy(a), 'i'); document.body.append(i); decoded(i, 'i'); say('at once', i); await wait(); say('later', i); await near(i); say('near', i); await near(i); say('again', i);
    },
    async in_markup({ wait, a, b, heard, say, near }) {
      const box = document.createElement('div'); document.body.append(box); box.innerHTML = `<p><img id=i loading=LAZY src="${a}"><img id=j loading=" lazy" src="${b}"></p>`;
      const [i, j] = box.querySelectorAll('img'); heard(i, 'i'); heard(j, 'j'); await wait(); say('i', i); say('j', j); await near(i); say('i near', i);
    },
    async a_loading_given_after_the_address({ log, wait, a, b, c, heard, say, near }) {
      const i = heard(document.createElement('img'), 'i'); i.src = a; i.loading = 'lazy'; document.body.append(i);
      const j = heard(document.createElement('img'), 'j'); document.body.append(j); j.src = b; j.setAttribute('loading', 'lazy');
      const k = heard(document.createElement('img'), 'k'); document.body.append(k); k.src = c; await 0; k.loading = 'lazy';
      await wait(); say('i', i); say('j', j); say('k', k); log.push('near'); await near(i); await near(j); say('i', i); say('j', j);
    },
    async another_address_while_it_waits({ wait, a, b, c, heard, say, near, lazy, decoded }) {
      const i = heard(lazy(a), 'i'); document.body.append(i); await wait(); decoded(i, 'first'); i.src = b; decoded(i, 'second'); await wait(); say('b', i); i.srcset = c + ' 1x'; await wait(); say('c', i); await near(i); say('near', i);
    },
    async no_address_while_it_waits({ wait, a, b, heard, say, near, lazy, decoded }) {
      const i = heard(lazy(a), 'i'); document.body.append(i); await wait(); decoded(i, 'i'); i.removeAttribute('src'); say('removed', i); await wait(); await near(i); say('near', i); i.removeAttribute('data-near'); i.src = b; await wait(); say('b', i);
    },
    async lazy_no_more({ log, wait, a, b, c, picture, heard, say, lazy }) {
      const all = [a, b, c, picture(5, 1)].map((src, n) => { const i = heard(lazy(src), 'ijkl'[n]); document.body.append(i); return i; }); await wait();
      const [i, j, k, l] = all; i.loading = 'eager'; j.removeAttribute('loading'); k.setAttribute('loading', 'x'); l.setAttribute('loading', 'LaZy'); log.push(all.map((e) => e.complete).join()); await wait(); for (const e of all) say('later', e);
    },
    async far_again_with_another_address({ wait, a, b, heard, say, near, lazy }) {
      const i = heard(lazy(a), 'i'); document.body.append(i); await near(i); i.removeAttribute('data-near'); await wait(); say('far again', i); i.src = b; await wait(); say('b', i);
    },
    async made_and_put_nowhere({ wait, a, b, heard, say, near, lazy, decoded }) {
      const i = heard(lazy(a), 'i'); decoded(i, 'i'); await wait(); say('nowhere', i); const div = document.createElement('div'); div.append(i); await wait(); say('in a tree', i); document.body.append(div); await wait(); say('far', i); div.remove(); i.src = b; await wait(); say('out again', i);
      document.body.append(div); await near(i); say('near', i);
    },
    async a_copy({ wait, a, b, c, heard, say, near, lazy }) {
      const i = lazy(a); document.body.append(i); await near(i); i.src = b; await wait(); say('i', i); i.removeAttribute('data-near'); const j = heard(i.cloneNode(), 'j'); document.body.append(j); await wait(); say('copy', j); j.src = c; await wait(); say('of another', j); await near(j); say('near', j);
    },
    async an_address_the_page_has({ wait, a, b, heard, say, lazy }) {
      const i = heard(document.createElement('img'), 'i'); i.src = a; document.body.append(i); await wait(); const j = heard(lazy(a), 'j'); document.body.append(j); await wait(); say('j', j); const k = heard(lazy(b), 'k'); document.body.append(k); await wait(); say('k', k); k.src = a; await wait(); say('k', k);
    },
    // (Broken at once, wherever it is, lazy or not.)
    async an_address_that_is_none({ log, wait }) {
      const kinds = { none: [], empty: [''], blank: ['  '], unreadable: ['http://['], 'empty set': [null, ''], 'both empty': ['', ''], 'blank set': [null, ' '], 'unreadable set': [null, 'http://[ 1x'], 'empty, with a set': ['', 'http://[ 1x'] };
      for (const [name, [src = null, srcset = null]] of Object.entries(kinds)) for (const loading of ['eager', 'lazy']) {
        const i = document.createElement('img'), told = []; for (const kind of ['load', 'error']) i.addEventListener(kind, () => told.push(kind));
        i.loading = loading; if (src !== null) i.src = src; if (srcset !== null) i.srcset = srcset; document.body.append(i);
        const at = [i.complete]; await 0; at.push(i.complete, i.currentSrc); await wait(50); log.push(`${name}, ${loading}: ${at.join(' ')} ${told.join()}`);
      }
    },
    async a_blob_let_go_of({ log, wait, heard, lazy, near }) {
      const url = URL.createObjectURL(new Blob([Uint8Array.from(atob('R0lGODlhAgABAIAAAAAAAP///ywAAAAAAgABAAACAkQBADs='), (x) => x.charCodeAt(0))], { type: 'image/gif' }));
      const i = heard(lazy(url), 'i'); document.body.append(i); await wait(); log.push(`${i.complete} ${i.naturalWidth}`); URL.revokeObjectURL(url); await near(i); log.push(`${i.complete} ${i.naturalWidth} ${i.currentSrc === url}`);
    },
    async in_a_picture({ log, wait, a, b, c, heard, say, near }) {
      const box = document.createElement('div'); box.innerHTML = `<picture><source srcset="${a}"><img loading=lazy src="${c}"></picture>`; document.body.append(box); const i = heard(box.querySelector('img'), 'i'); await wait(); say('a', i); box.querySelector('source').srcset = b; await wait(); say('b', i); await near(i); say('near', i);
    },
    async an_eager_one_made_lazy({ wait, a, b, heard, say }) {
      const i = heard(document.createElement('img'), 'i'); document.body.append(i); i.src = a; await wait(); i.loading = 'lazy'; await wait(); say('lazy', i); i.src = b; await wait(); say('b', i);
    },
  },
})
