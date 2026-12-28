// What the page LilyFrame Web says, in both languages. The sentences of sections 1, 2 and 4 are those of web/, already read over.
export const words = {
  en: {
    title: 'The same app, in the browser too.', lead: 'You write one project. LilyFrame makes an app of it, which it draws itself, or a web page, which your visitor’s browser draws.', code: 'See the code', size: 'Compare the sizes',
    app: 'As an app, LilyFrame draws it', web: 'On the web, the browser draws it', address: 'your-site.com', name: 'Runs', pick: 'The same app, in a window and in a browser', note: 'A real Froglet app, compiled for the web. Here your browser draws both sides, only the frame changes.',
    sizes: 'What your visitor receives', sizesLead: 'The same small counter, written with each of them. The shorter the bar, the less your visitor has to load.', bytes: 'bytes',
    names: { lily: ['LilyFrame', 'in .fletx'], vue: ['Vue', '3.5.48'], svelte: ['Svelte', '5.63.0'], react: ['React and React DOM', '19.3.1'] },
    rank: 'A little over half of Vue or Svelte, and five times less than React.', how: 'On this counter: every file served, compressed with gzip level 9. 27 December 2026, Vue and React the day before.',
    full: 'A complete framework.', fullLead: 'The same project gives the page and the app.',
    all: '<a>Components with checked arguments</a>, <a>state, derived values, effects and lists</a>, <a>values shared between files</a>, <a>styles</a>, <a>pages and routes</a>, <a>WebGL</a>.',
    steps: ['A component says what it expects. A mistake shows when you build, long before your visitor.', 'You add a run. The total, the tab, the drawing and the list follow.', 'The runs live in one file. The others read them, and always agree.', 'Colours have a name. At night the names take other values, and the app follows.', 'Each run has its page and its address.', 'The graphics card draws too, as an app on macOS 27. This map is one short shader.'],
    call: ['&lt;Run name="Canal" far=<s>"far away"</s> minutes={35} <span class="one">open={show}/&gt;</span>', '&lt;Run name="Canal" far=<b>{5.2}</b> minutes={35} <span class="one">open={show}/&gt;</span>'], built: 'It builds, and the line is there.',
    learn: 'Follow the first lesson', compare: 'Compare the app with Electron and Tauri', two: 'One project, two outputs', twoLead: 'You write it once. You ship the app, the page, or both.',
    ways: [['An app', 'LilyFrame draws it, in its own window. You hand over an app, with its engine.'], ['A web page', 'The visitor’s browser draws it, in a tab, from a link. You hand over a few files, on any host.']],
  },
  fr: {
    title: 'La même app, aussi dans le navigateur.', lead: 'Vous écrivez un seul projet. LilyFrame en fait une app, qu’il dessine lui-même, ou une page web, que le navigateur de votre visiteur dessine.', code: 'Voir le code', size: 'Comparer les tailles',
    app: 'En app, LilyFrame la dessine', web: 'Sur le web, le navigateur la dessine', address: 'votre-site.fr', name: 'Courses', pick: 'La même app, dans une fenêtre et dans un navigateur', note: 'Une vraie app en Froglet, compilée pour le web. Ici, votre navigateur dessine les deux côtés, seul le cadre change.',
    sizes: 'Ce que votre visiteur reçoit', sizesLead: 'Le même petit compteur, écrit avec chacun d’eux. Plus la barre est courte, moins votre visiteur a de choses à charger.', bytes: 'octets',
    names: { lily: ['LilyFrame', 'en .fletx'], vue: ['Vue', '3.5.48'], svelte: ['Svelte', '5.63.0'], react: ['React et React DOM', '19.3.1'] },
    rank: 'Presque deux fois moins que Vue et Svelte, et cinq fois moins que React.', how: 'Sur ce compteur\u00a0: tous les fichiers livrés, compressés en gzip niveau 9. 27 décembre 2026, Vue et React la veille.',
    full: 'Un framework complet.', fullLead: 'Le même projet donne la page et l’app.',
    all: '<a>Composants aux arguments vérifiés</a>, <a>état, valeurs dérivées, effets et listes</a>, <a>valeurs partagées entre fichiers</a>, <a>styles</a>, <a>pages et routes</a>, <a>WebGL</a>.',
    steps: ['Un composant dit ce qu’il attend. Une erreur se voit à la compilation, bien avant votre visiteur.', 'Vous ajoutez une course. Le total, l’onglet, le dessin et la liste suivent.', 'Les courses sont dans un seul fichier. Les autres les lisent, et sont toujours d’accord.', 'Les couleurs ont un nom. La nuit, ces noms changent de valeur, et l’app suit.', 'Chaque course a sa page et son adresse.', 'La carte graphique dessine aussi, en app sur macOS 27. Ce relief tient en un petit shader.'],
    call: ['&lt;Run name="Le canal" far=<s>"loin"</s> minutes={35} <span class="one">open={show}/&gt;</span>', '&lt;Run name="Le canal" far=<b>{5.2}</b> minutes={35} <span class="one">open={show}/&gt;</span>'], built: 'Ça compile, et la ligne est là.',
    learn: 'Suivre la première leçon', compare: 'Comparer l’app avec Electron et Tauri', two: 'Un projet, deux sorties', twoLead: 'Vous l’écrivez une fois. Vous livrez l’app, la page, ou les deux.',
    ways: [['Une app', 'LilyFrame la dessine, dans sa propre fenêtre. Vous donnez une app, avec son moteur.'], ['Une page web', 'Le navigateur du visiteur la dessine, dans un onglet, depuis un lien. Vous donnez quelques fichiers, chez n’importe quel hébergeur.']],
  },
}
