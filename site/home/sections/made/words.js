// What the page does not say in small letters: the sizes are in both languages, with gzip level 9. Already in Froglet and MOSS: the menu, the first screen, the AI and
// Scalpel pages, all the documentation. The other sections of the page are still in JavaScript, written by hand.
export const strings = {
  en: {
    title: 'This site is made in LilyFrame.', under: 'And in Froglet.', lead: 'This pink button is at the top of the page. We write it in <b data-strong>Froglet</b>, <code>frog</code> turns it into <b data-strong=leaf>JavaScript</b>, and your browser gets it compressed. The figures count the menu and the first screen.',
    button: 'Change a page', drawn: 'What you see', stages: 'The same button, three times', parts: ['We write', 'frog compiles', 'You receive'], unit: 'KB',
    says: [n => `${n} lines`, n => n, n => n], of: ['of Froglet and MOSS', 'of JavaScript and CSS', 'once compressed'], cut: ', in extracts', bytes: 'The first bytes of the file, once compressed. One square, one byte.',
    web: 'See what a visitor receives', froglet: 'Discover Froglet',
  },
  fr: {
    title: 'Ce site est fait en&nbsp;LilyFrame.', under: 'Et en Froglet.', lead: 'Ce bouton rose est en haut de la page. Nous l’écrivons en <b data-strong>Froglet</b>, <code>frog</code> en fait du <b data-strong=leaf>JavaScript</b>, et votre navigateur le reçoit compressé. Les chiffres comptent le menu et le premier écran.',
    button: 'Modifier une page', drawn: 'Ce que vous voyez', stages: 'Le même bouton, trois fois', parts: ['On écrit', 'frog compile', 'Vous recevez'], unit: 'Ko',
    says: [n => `${n} lignes`, n => n, n => n], of: ['de Froglet et de MOSS', 'de JavaScript et de CSS', 'une fois compressés'], cut: ', par extraits', bytes: 'Les premiers octets du fichier, une fois compressé. Un carré, un octet.',
    web: 'Voir ce que reçoit un visiteur', froglet: 'Découvrir Froglet',
  },
}
