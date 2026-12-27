// B: the six windows are six pages of the site, by their real pictures. The pond itself (light, water, reflections) is not touched: b.html gives it these instead of its own.
const picture = (id, name, url, src, small, near, door, glow, device, look) => ({ id: `door ${id}`, url, device, near, small, glow, name: { fr: name, en: name }, html: () => `<b>${name}</b><img src="${new URL(src, import.meta.url)}" alt="">`, mount: e => { e.style.setProperty('--door', door); if (door === '#3555D9') e.style.setProperty('--say', '#fff'); if (look) e.style.setProperty('--look', look); return { glow } } })
const compare = { id: 'door compare', url: 'compare/', device: 'post', near: 0, small: [172, 250], glow: '#4FB36B', name: { fr: 'Comparer', en: 'Compare' }, html: () => '<b>Comparer</b><ul><li><i style="height:41px"></i>LilyFrame<strong>28,8 Mo</strong></li><li><i style="height:134px"></i>Electron<strong>94,1 Mo</strong></li></ul>', mount: e => { e.style.setProperty('--door', '#4FB36B'); return { glow: '#4FB36B' } } }
export const SIX = [
  picture('create', 'Créer une app', 'create/', 'tasks.jpg', [206, 290], 1, '#FFD175', '#FFD175', 'laptop', '50% 0'),
  picture('web', 'LilyFrame Web', 'web/', 'counter.jpg', [172, 236], 0, '#3555D9', '#3555D9', 'wall'),
  picture('games', 'Jeux et temps réel', 'games/', '../previews/games.jpg', [364, 268], 1, '#F78BB6', '#F78BB6', 'phone'),
  picture('nano', 'Nano', 'nano/', '../previews/nano.jpg', [196, 194], 0, '#FF8C6B', '#FF8C6B', 'watch'),
  picture('enterprise', 'Entreprises', 'enterprise/', '../previews/enterprise.jpg', [244, 212], 1, '#F3F0E2', '#F3E3B4', 'car'),
  compare,
]
