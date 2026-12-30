export const strings = {
  en: {
    title: 'Write it once. Adapt&nbsp;where&nbsp;it matters.', under: 'Inspired by Kotlin Multiplatform.',
    lead: 'Saving a drawing is the same code everywhere. The light tap under the finger is not: an iPhone wants <b data-strong>Swift</b>, Android wants <b data-strong=leaf>Kotlin</b>. Forget one of them, and <code>frog</code> tells you before you ship.',
    pick: 'The device', devices: { ios: 'iPhone', android: 'Android', macos: 'Mac', windows: 'Windows', linux: 'Linux', web: 'Web' },
    shared: 'the same for all six', own: 'one part for each', native: { ios: 'called on iPhone', android: 'called on Android' }, where: { macos: 'on a Mac', windows: 'on Windows', linux: 'on Linux', web: 'on the Web' }, none: n => `Nothing more to write ${n}: <code>vibrate</code> answers <code>false</code>.`,
    app: 'Pond', drawing: 'Lotus', save: 'Save', off: 'No program', forget: { ios: 'Forget the iPhone', android: 'Forget Android' }, back: 'Put it back', docs: 'The guide to each platform',
    note: 'The idea comes from Kotlin Multiplatform, or KMP: one shared declaration, and one body for each platform. The answers of frog are copied from a real run, on 30 December 2026. The Swift and Kotlin files pass their own compilers; we have not run them on a phone yet, and the devices are drawn here.',
  },
  fr: {
    title: 'Écrivez une fois. Adaptez&nbsp;où&nbsp;il&nbsp;faut.', under: 'Inspiré de Kotlin Multiplatform.',
    lead: 'Enregistrer un dessin, c’est le même code partout. La petite vibration sous le doigt, non : l’iPhone la veut en <b data-strong>Swift</b>, Android en <b data-strong=leaf>Kotlin</b>. Si vous en oubliez un, <code>frog</code> vous le dit avant la livraison.',
    pick: 'L’appareil', devices: { ios: 'iPhone', android: 'Android', macos: 'Mac', windows: 'Windows', linux: 'Linux', web: 'Web' },
    shared: 'le même pour les six', own: 'une part pour chacun', native: { ios: 'appelé sur iPhone', android: 'appelé sur Android' }, where: { macos: 'sur Mac', windows: 'sous Windows', linux: 'sous Linux', web: 'sur le Web' }, none: n => `Rien de plus à écrire ${n} : <code>vibrate</code> répond <code>false</code>.`,
    app: 'Étang', drawing: 'Lotus', save: 'Enregistrer', off: 'Pas de programme', forget: { ios: 'Oublier l’iPhone', android: 'Oublier Android' }, back: 'Le remettre', docs: 'Le guide de chaque plateforme',
    note: 'L’idée vient de Kotlin Multiplatform, ou KMP : une déclaration commune, et un corps pour chaque plateforme. Les réponses de frog sont copiées d’un vrai passage, le 30 décembre 2026. Les fichiers Swift et Kotlin passent dans leurs propres compilateurs ; nous ne les avons pas encore lancés sur un téléphone, et les appareils sont dessinés ici.',
  },
}
