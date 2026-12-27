export const WORDS = {
  en: {
    title: ['A page in', 'your own program.'],
    lead: 'LilyFrame draws a page, in Froglet or in HTML, inside your program. Here the page is the lamp. Change one side and the other follows.',
    app: 'Lights', clock: h => `Lights, ${h % 12 || 12} ${h < 12 ? 'am' : 'pm'}`, rooms: ['Living room', 'Kitchen', 'Hall', 'Bedroom', 'Study'], percent: '%', off: 'Off', less: n => `Dim by ${n}`, colours: ['Gold', 'Pink', 'Green', 'White'],
    tabs: { lamp: 'The page', rules: 'The rules' }, state: 'Runs on macOS. Windows and Linux are next.', docs: 'Documentation',
    needs: { Avalonia: 'Avalonia 11.2 and .NET 10', 'C#': '.NET Standard 2.0 and later', Swift: 'SwiftUI or AppKit, macOS 13 and later', Java: 'Java 22 and later, with Swing', Python: 'Python 3.9 and later, with tkinter', Rust: 'Rust, 2024 edition', Node: 'Node 26, or Deno 2.9', 'C++': 'C++17', C: 'C11' },
    foot: {
      lamp: 'Here your browser plays both sides. Making a game? Godot, Unity, Unreal Engine\u00a05 and FrogEngine are <a href="#game">just above</a>.',
      rules: 'With the <code>watch</code> option, the running program picks up the rule you save. While you develop, a call that never ends is stopped, and you get its file and its line.',
    },
    // said aloud only
    names: 'The language of your program', page: 'The page: the lamp', faces: 'The file read by the program', light: 'Light', by: 'by how much', hour: 'the hour', room: 'The room', colour: 'The colour of the lamp', terminal: 'Terminal',
    run: { open: 'Open the file again', room: 'Another room', dim: 'Call dim', style: 'Another colour', level: 'Call level' }, rule: { dusk: 'dusk', night: 'night', low: 'low' },
  },
  fr: {
    title: ['Une page dans', 'votre programme.'],
    lead: 'LilyFrame dessine une page, en Froglet ou en HTML, dans votre programme. Ici, la page, c’est la lampe. Changez un côté\u00a0: l’autre suit.',
    app: 'Lumières', clock: h => `Lumières, ${h}\u00a0h`, rooms: ['Salon', 'Cuisine', 'Entrée', 'Chambre', 'Bureau'], percent: '\u00a0%', off: 'Éteinte', less: n => `Baisser de ${n}`, colours: ['Or', 'Rose', 'Vert', 'Blanc'],
    tabs: { lamp: 'La page', rules: 'Les règles' }, state: 'Fonctionne sur macOS. Windows et Linux viennent ensuite.', docs: 'Documentation',
    needs: { Avalonia: 'Avalonia 11.2 et .NET 10', 'C#': '.NET Standard 2.0 et suivants', Swift: 'SwiftUI ou AppKit, macOS 13 et suivants', Java: 'Java 22 et suivants, avec Swing', Python: 'Python 3.9 et suivants, avec tkinter', Rust: 'Rust, édition 2024', Node: 'Node 26, ou Deno 2.9', 'C++': 'C++17', C: 'C11' },
    foot: {
      lamp: 'Ici, votre navigateur joue les deux côtés. Vous faites un jeu\u00a0? Godot, Unity, Unreal Engine\u00a05 et FrogEngine sont <a href="#game">juste au-dessus</a>.',
      rules: 'Avec l’option <code>watch</code>, le programme en cours reprend la règle que vous enregistrez. Pendant le développement, un appel qui ne finit jamais est arrêté, et vous avez son fichier et sa ligne.',
    },
    names: 'Le langage de votre programme', page: 'La page\u00a0: la lampe', faces: 'Le fichier lu par le programme', light: 'Lumière', by: 'de combien', hour: 'l’heure', room: 'La pièce', colour: 'La couleur de la lampe', terminal: 'Terminal',
    run: { open: 'Rouvrir le fichier', room: 'Une autre pièce', dim: 'Appeler dim', style: 'Une autre couleur', level: 'Appeler level' }, rule: { dusk: 'le soir', night: 'la nuit', low: 'la veilleuse' },
  },
}
