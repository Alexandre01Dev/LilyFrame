// The words of the page about tests. Every figure comes from results.js, which LilyFrame's own runs have filled (make/make.mjs).
import { RESULTS } from './results.js'
const fr = n => String(n).replace('.', ',')
export const strings = {
  en: {
    page: 'Test your app with LilyFrame', about: 'Write what a person would do. LilyFrame does it in your app, without opening a window, and tells you what breaks.',
    title: 'Test your app without touching it.', lead: 'Write what a person would do. LilyFrame does it in your app, without opening a window, and tells you what breaks.',
    write: 'Language of the test', names: 'The same names as Playwright.', state: 'State of the app', good: 'The app works', bug: 'The app has a bug',
    scene: 'A small shop on a computer, a tablet and a phone. The same test plays on the three.', done: n => `Passed in ${n} ms`, got: '€14 instead of €28',
    slow: 'Slowed down here. The times shown are the real ones, measured on a Mac M2 on 28 December 2026.', said: ['The test passed on the three screens.', 'The test failed: the total should be €28, it is €14.'], miss: 'expected €28, found €14',
    changes: { title: 'See what moved.', lead: 'LilyFrame keeps a picture of your app and compares it with the next one. What is the same goes dark. What changed lights up.', pick: 'What changed', before: 'Before', after: 'After', slide: 'Lay one picture on the other', apart: 'Side by side', over: 'One on the other', kinds: { price: ['A price', p => `${p}% of the picture changed. The yellow lily went from €12 to €21.`], colour: ['A colour', p => `${p}% of the picture changed. The pink of the button is a little darker.`], space: ['A space', p => `${p}% of the picture changed. Four pixels more under each flower, and the text moves down.`] }, share: n => n },
    wall: { title: 'One test, many uses.', pick: 'A use', note: 'Every picture here was taken by LilyFrame, without a window, on 28 December 2026.', kinds: {
      sizes: ['Every size', 'Phone, tablet and computer, light and dark. You see the six at a glance before you publish.', 'The shop on a computer, a tablet and a phone, in light and dark colours.'],
      langs: ['Every language', 'In German, the button is longer and touches the price. One picture per language is enough to see it.', 'The shop on a phone in French, English, German, Spanish, Italian and Polish. In German, the button touches the price.', 'It touches the price'],
      form: ['Wrong answers', 'An incomplete address must not go through. The test types it, then checks the message.', 'Three pictures: an empty field, an incomplete address, then the message.', 'The message is there'],
      bug: ['Replay a bug', 'One picture per step shows where it goes wrong: there are two flowers, and the total stays the same.', 'Four pictures of the same test, step by step. On the last one the total is wrong.', 'Two flowers, still €14'],
      posters: ['Pictures to share', 'One page as a model, and a poster for each product. If a price changes, one command takes them again.', 'Four posters, one for each flower.'],
      guide: ['The pictures of a guide', 'One command takes them again for each version. Part of LilyFrame’s documentation is made this way.', 'Three pictures of a guide: search, add, order.', ['1. Search for a flower.', '2. Add it to the cart.', '3. Order.']],
    } },
    end: { title: 'Your first test is a few lines long.', lead: 'It goes in a file beside your LilyFrame app. You run it before each version, or your AI does it for you.', start: 'Write my first test', ai: 'With an AI', web: 'The invisible browser' },
  },
  fr: {
    page: 'Testez votre app avec LilyFrame', about: 'Écrivez ce que ferait une personne. LilyFrame le fait dans votre app, sans ouvrir de fenêtre, et vous dit ce qui casse.',
    title: 'Testez votre app sans y toucher.', lead: 'Écrivez ce que ferait une personne. LilyFrame le fait dans votre app, sans ouvrir de fenêtre, et vous dit ce qui casse.',
    write: 'Langage du test', names: 'Les mêmes noms que Playwright.', state: 'État de l’app', good: 'L’app marche', bug: 'L’app a un bug',
    scene: 'Une petite boutique sur un ordinateur, une tablette et un téléphone. Le même test se joue sur les trois.', done: n => `Réussi en ${n} ms`, got: '14 € au lieu de 28 €',
    slow: 'Ralenti ici. Les temps affichés sont les vrais, mesurés sur un Mac M2 le 28 décembre 2026.', said: ['Le test est réussi sur les trois écrans.', 'Le test a échoué : le total devrait être 28 €, il est de 14 €.'], miss: '28\u00a0€ attendus, 14\u00a0€ trouvés',
    changes: { title: 'Voyez ce qui a bougé.', lead: 'LilyFrame garde une image de votre app et la compare à la suivante. Ce qui est pareil s’éteint. Ce qui a changé s’allume.', pick: 'Ce qui a changé', before: 'Avant', after: 'Après', slide: 'Poser une image sur l’autre', apart: 'Côte à côte', over: 'L’une sur l’autre', kinds: { price: ['Un prix', p => `${fr(p)}\u00a0% de l’image a changé. Le nénuphar jaune est passé de 12\u00a0€ à 21\u00a0€.`], colour: ['Une couleur', p => `${fr(p)}\u00a0% de l’image a changé. Le rose du bouton est un peu plus foncé.`], space: ['Un espace', p => `${fr(p)}\u00a0% de l’image a changé. Quatre pixels de plus sous chaque fleur, et le texte descend.`] } },
    wall: { title: 'Un test sert à bien des choses.', pick: 'Un usage', note: 'Toutes ces images ont été prises par LilyFrame, sans fenêtre, le 28 décembre 2026.', kinds: {
      sizes: ['Toutes les tailles', 'Téléphone, tablette et ordinateur, en clair et en sombre. Vous voyez les six d’un coup d’œil avant de publier.', 'La boutique sur un ordinateur, une tablette et un téléphone, en clair et en sombre.'],
      langs: ['Toutes les langues', 'En allemand, le bouton est plus long et touche le prix. Une image par langue suffit pour le voir.', 'La boutique sur un téléphone en français, anglais, allemand, espagnol, italien et polonais. En allemand, le bouton touche le prix.', 'Le bouton touche le prix'],
      form: ['Les mauvaises réponses', 'Une adresse incomplète ne doit pas passer. Le test l’écrit, puis vérifie le message.', 'Trois images : un champ vide, une adresse incomplète, puis le message.', 'Le message est là'],
      bug: ['Revoir un bug', 'Une image à chaque geste montre où ça se passe\u00a0: il y a deux fleurs, et le total n’a pas bougé.', 'Quatre images du même test, geste après geste. Sur la dernière, le total est faux.', 'Deux fleurs, toujours 14\u00a0€'],
      posters: ['Des images à partager', 'Une page sert de modèle, et chaque produit a son affiche. Un prix change\u00a0? Une commande les refait.', 'Quatre affiches, une par fleur.'],
      guide: ['Les images d’un mode d’emploi', 'Une commande les refait à chaque version. Une partie de la documentation de LilyFrame est faite ainsi.', 'Trois images d’un mode d’emploi : chercher, ajouter, commander.', ['1. Cherchez une fleur.', '2. Ajoutez-la au panier.', '3. Commandez.']],
    } },
    end: { title: 'Votre premier test tient en quelques lignes.', lead: 'Il se range dans un fichier à côté de votre app LilyFrame. Vous le lancez avant chaque version, ou votre IA s’en charge.', start: 'Écrire mon premier test', ai: 'Avec une IA', web: 'Le navigateur invisible' },
  },
}
export { RESULTS }
