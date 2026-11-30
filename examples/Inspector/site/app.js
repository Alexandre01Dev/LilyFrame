// What the demo page does when it starts and when Refresh is pressed: requests the Network panel lists, and storage
// the Application panel shows (docs/inspector.md).
'use strict';

const visitorsEl = document.getElementById('visitors');
let visitors = 12480;

async function loadStats() {
  const res = await fetch('data/stats.json', { headers: { Accept: 'application/json' } });
  const stats = await res.json();
  visitors = stats.visitors;
  visitorsEl.textContent = visitors.toLocaleString('en-US');
  return stats;
}

function loadEvents() {
  const xhr = new XMLHttpRequest();
  xhr.open('GET', 'data/events.json');
  xhr.setRequestHeader('Accept', 'application/json');
  xhr.addEventListener('load', () => console.log('events: ' + xhr.responseText.length + ' bytes'));
  xhr.send();
}

function remember() {
  try {
    localStorage.setItem('theme', 'dark');
    localStorage.setItem('lastVisit', new Date(2026, 10, 30, 9, 41).toISOString());
    localStorage.setItem('dashboard', JSON.stringify({ cards: ['visitors', 'signups', 'pads'], compact: false, refresh: 30 }));
    sessionStorage.setItem('tab', 'overview');
    document.cookie = 'pond_session=f7a2c91e; path=/';
    document.cookie = 'consent=analytics; path=/';
  } catch (e) {
    console.warn('storage: ' + e);
  }
}

function keepFrogs() {
  if (!globalThis.indexedDB) return;
  const open = indexedDB.open('pond', 2);
  open.onupgradeneeded = () => {
    const db = open.result;
    if (!db.objectStoreNames.contains('frogs')) {
      const frogs = db.createObjectStore('frogs', { keyPath: 'id' });
      frogs.createIndex('pad', 'pad');
    }
    if (!db.objectStoreNames.contains('jumps')) db.createObjectStore('jumps', { autoIncrement: true });
  };
  open.onsuccess = () => {
    const db = open.result;
    const tx = db.transaction(['frogs', 'jumps'], 'readwrite');
    const frogs = tx.objectStore('frogs');
    for (const [id, name, pad] of [[1, 'Ribbit', 4], [2, 'Hopper', 1], [3, 'Lily', 4], [12, 'Croak', 2]]) frogs.put({ id, name, pad, color: 'green' });
    tx.objectStore('jumps').add({ frog: 12, from: 3, to: 4, at: '09:41' });
    tx.oncomplete = () => db.close();
  };
}

remember();
keepFrogs();
loadStats().catch((e) => console.error('stats: ' + e));
loadEvents();
// A request that fails, as the Network panel shows one.
fetch('data/missing.json').then((r) => { if (!r.ok) console.warn('missing.json: ' + r.status); }).catch(() => {});

document.getElementById('refresh').addEventListener('click', async () => {
  await loadStats();
  visitors += Math.round(Math.random() * 40);
  visitorsEl.textContent = visitors.toLocaleString('en-US');
  localStorage.setItem('lastRefresh', String(Date.now()));
  console.log('refreshed: ' + visitors);
});
