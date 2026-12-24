// score.js: what the film says, and when (in seconds). film.js reads this; the page shows it, and one can change it there.
export const COUNT = 150, RATE = 30, LONG = COUNT / RATE, REST = COUNT - 1 // REST: the picture one sees when nothing may move; the first one goes on from it
export const PETALS = { pink: ['#FFC9DC', '#F78BB6', '#DD5F92'], white: ['#FFFFFF', '#E9F1E4', '#BFD3BE'], yellow: ['#FFF3C4', '#FFD25A', '#E3A72C'], violet: ['#DCCBFA', '#A986E6', '#7D57C2'], coral: ['#FFC4BC', '#FF8F83', '#E2574A'] } // light, middle, dark
export const FEW = 3, MANY = 5 // shares
export const scores = {
  en: { title: 'Your lily pad has arrived.', below: 'The last share is for you.', shares: 4, petals: 'pink', arrives: 0, measure: 1.2, cut: 1.75, leave: 2.2, words: 3.0 },
  fr: { title: 'Votre nénuphar est arrivé.', below: 'La dernière part est pour vous.', shares: 4, petals: 'pink', arrives: 0, measure: 1.2, cut: 1.75, leave: 2.2, words: 3.0 },
}
