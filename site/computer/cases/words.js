// What Unbound does on real applications. Sources: docs/electron-compat.md (1970), docs/cef-runtime.md (255-271), docs/tauri-compat.md,
// docs/webview2-runtime.md.
export const strings = {
  en: {
    title: 'Tried on real applications.',
    code: { name: 'Code - OSS', say: 'The free version of VS Code, on macOS. Pick an action.', steps: ['Open', 'Write', 'Use the terminal', 'Save'],
      done: ['The folder is open, and the code is in colour.', 'A line is written in the file.', 'A real shell answers.', 'The file is on the disk.'],
      note: 'Illustration. Tried on 29 November 2026.', hello: 'hello', picture: 'A code editor: the files of a folder, a coloured page of code and a terminal' },
    asks: { title: 'What each app needs', rows: [['Electron', 'Nothing to change: Unbound opens it from its folder. macOS first.'], ['Tauri 2', 'Change the runtime, then build again. On Windows.'], ['WebView2', 'Tell the app where Unbound is. The app itself is not modified. On Windows.'], ['CEF', 'Put Unbound’s library in place of <code>libcef.dll</code>. On Windows, with OBS Studio.']] },
    stream: { name: 'OBS Studio, lighter', say: 'OBS shows web pages with CEF. Here is the same scene, with one page in it, drawn by OBS’s own CEF, then by Unbound.', sides: ['With CEF', 'With Unbound'], rows: [['Memory (private)', 321, 247, 'MB'], ['Processes', 7, 3, '']],
      note: 'Private memory, OBS included. Measured on 12 December 2026 on Windows 11.' },
  },
  fr: {
    title: 'Essayé sur de vraies applications.',
    code: { name: 'Code - OSS', say: 'La version libre de VS Code, sur macOS. Choisissez une action.', steps: ['Ouvrir', 'Écrire', 'Lancer le terminal', 'Enregistrer'],
      done: ['Le dossier est ouvert, et le code est en couleurs.', 'Une ligne s’écrit dans le fichier.', 'Un vrai terminal répond.', 'Le fichier est sur le disque.'],
      note: 'Illustration. Essayé le 29 novembre 2026.', hello: 'bonjour', picture: 'Un éditeur de code\u00a0: les fichiers d’un dossier, une page de code en couleurs et un terminal' },
    asks: { title: 'Ce qu’il faut à chaque application', rows: [['Electron', 'Rien à changer\u00a0: Unbound l’ouvre depuis son dossier. macOS d’abord.'], ['Tauri 2', 'Changez le moteur d’exécution, puis recompilez. Sous Windows.'], ['WebView2', 'Indiquez à l’application où se trouve Unbound. Elle n’est pas modifiée. Sous Windows.'], ['CEF', 'Mettez la bibliothèque d’Unbound à la place de <code>libcef.dll</code>. Sous Windows, avec OBS Studio.']] },
    stream: { name: 'OBS Studio, allégé', say: 'OBS affiche des pages web avec CEF. Voici la même scène, avec une page dedans, dessinée par le CEF d’OBS, puis par Unbound.', sides: ['Avec CEF', 'Avec Unbound'], rows: [['Mémoire vive (privée)', 321, 247, 'Mo'], ['Processus', 7, 3, '']],
      note: 'Mémoire privée, OBS compris. Mesuré le 12\u00a0décembre\u00a02026 sous Windows 11.' },
  },
}
