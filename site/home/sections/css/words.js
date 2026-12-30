// What was measured, and the words of the section. The figures are those of the documentation (inside/fidelity, reference/css/browsers), of docs/browser-tests.md and of
// docs/css-support.md: the pages on 24 December 2026, the values and what each engine takes on 28 December 2026.
export const WALLS = { pages: { all: 30822, same: 29958 }, values: { all: 116574, same: 116567 } }
/** The share of the CSS in MDN's table that each engine takes, in percent: everything, then by kind. In the order of the columns. */
export const ENGINES = ['Chrome', 'LilyFrame', 'Safari', 'Firefox']
export const KNOWN = { all: [92, 89, 85, 78], properties: [90, 84, 79, 70], values: [93, 90, 86, 80], selectors: [88, 76, 75, 67], rules: [89, 99, 75, 74], functions: [96, 96, 95, 88] }

export const strings = {
  en: {
    title: 'Your CSS, to&nbsp;the half&nbsp;pixel.', views: { pages: 'Page by page', values: 'Value by value' }, choose: 'What is compared',
    leads: { pages: '30,822 pages of <b data-strong=leaf>CSS tests</b>, the ones that browsers share. On <b data-strong>97.2%</b> of them, LilyFrame puts every box where Chrome does.', values: 'What does each <b data-strong=leaf>CSS value</b> give, and what is drawn? LilyFrame and Edge answered 116,574 times. <b data-strong>Seven answers</b> differ.' },
    each: { pages: 'One square, one page.', values: 'One square, one question.' }, same: { pages: 'pages laid out like Chrome', values: 'answers the same as Edge' }, left: { pages: 'not yet', values: 'differ' },
    known: 'The CSS that each one knows', kinds: { all: 'All', properties: 'Properties', values: 'Values', selectors: 'Selectors', rules: 'Rules', functions: 'Functions' }, kind: 'Kind of CSS',
    how: 'How it is measured', list: 'CSS beside the browsers', percent: v => v + '%',
    note: 'Pages: 24 December 2026, beside Chromium 152. Every box is compared, not the colours nor the shapes of the letters. Values: 28 December 2026 on Windows, beside Edge 159. The CSS that Chrome 159, Safari 27.3 and Firefox 162 know comes from MDN’s table; LilyFrame was asked, entry by entry.',
  },
  fr: {
    title: 'Votre CSS, au&nbsp;demi&#8209;pixel.', views: { pages: 'Page par page', values: 'Valeur par valeur' }, choose: 'Ce qui est comparé',
    leads: { pages: '30 822 pages de <b data-strong=leaf>tests CSS</b>, celles que partagent les navigateurs. Sur <b data-strong>97,2 %</b> d’entre elles, LilyFrame place chaque boîte comme Chrome.', values: 'Que donne chaque <b data-strong=leaf>valeur CSS</b>, et qu’est-ce qui est dessiné ? LilyFrame et Edge ont répondu 116 574 fois. <b data-strong>Sept réponses</b> diffèrent.' },
    each: { pages: 'Un carré, une page.', values: 'Un carré, une question.' }, same: { pages: 'pages placées comme Chrome', values: 'réponses identiques à Edge' }, left: { pages: 'pas encore', values: 'différentes' },
    known: 'Le CSS que chacun connaît', kinds: { all: 'Tout', properties: 'Propriétés', values: 'Valeurs', selectors: 'Sélecteurs', rules: 'Règles', functions: 'Fonctions' }, kind: 'Genre de CSS',
    how: 'Comment c’est mesuré', list: 'Le CSS face aux navigateurs', percent: v => v + ' %',
    note: 'Pages : 24 décembre 2026, face à Chromium 152. Chaque boîte est comparée, pas les couleurs ni la forme des lettres. Valeurs : 28 décembre 2026 sous Windows, face à Edge 159. Le CSS que connaissent Chrome 159, Safari 27.3 et Firefox 162 vient de la table de MDN ; LilyFrame a été interrogé, entrée par entrée.',
  },
}
