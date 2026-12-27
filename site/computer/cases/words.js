// What was tried with Unbound, and what is missing. Sources: docs/electron-compat.md (1970, 2092-2117, series 1), docs/cef-runtime.md
// (255-271), docs/tauri-compat.md, docs/webview2-runtime.md. A figure that goes the wrong way is shown like the others.
export const strings = {
  en: {
    title: 'Tried on real applications.',
    code: { name: 'Code - OSS', say: 'The free version of VS Code, on macOS. Pick an action.', steps: ['Open', 'Write', 'Use the terminal', 'Save'],
      done: ['The folder is open, and the code is in colour.', 'A line is written in the file.', 'A real shell answers.', 'The file is on the disk.'],
      note: 'A drawing, not a capture. Tried on 29 November 2026, without the chat.', hello: 'hello', picture: 'A code editor: the files of a folder, a coloured page of code and a terminal' },
    asks: { title: 'What each app needs', rows: [['Electron', 'Nothing to change: Unbound opens it from its folder. macOS first.'], ['Tauri 2', 'On Windows, change the runtime and build again. One small program tried so far.'], ['WebView2', 'On Windows, tell the app where Unbound is. The app itself is not modified. Two small programs tried.'], ['CEF', 'On Windows, put Unbound’s library in place of <code>libcef.dll</code>. Tried with OBS Studio.']] },
    limits: { title: 'Today’s limits', rows: ['Memory is not better yet. In the ordinary setup, Code - OSS took 1,566 MB with Unbound, and VS Code 976 MB with Electron. Late November 2026, on an M1 Pro Mac.', 'Few applications have been tried. Yours may need work, or may not start.', 'Unbound Browser does not enforce a page’s security policy (CSP), and page processes are not isolated by the system. Do not use it for what must stay secret.'] },
    stream: { name: 'Also tried: OBS Studio', say: 'OBS shows web pages with CEF. Here is the same scene, with one page in it, drawn by OBS’s own CEF, then by Unbound.', sides: ['With CEF', 'With Unbound'], rows: [['Memory (private)', 321, 247, 'MB'], ['Graphics memory', 65, 80, 'MB'], ['Processes', 7, 3, '']],
      note: 'Measured on 12 December 2026 on Windows 11, OBS included, two runs kept out of three. Graphics memory goes up.' },
  },
  fr: {
    title: 'Essayé sur de vraies applications.',
    code: { name: 'Code - OSS', say: 'La version libre de VS Code, sur macOS. Choisissez une action.', steps: ['Ouvrir', 'Écrire', 'Lancer le terminal', 'Enregistrer'],
      done: ['Le dossier est ouvert, et le code est en couleurs.', 'Une ligne s’écrit dans le fichier.', 'Un vrai terminal répond.', 'Le fichier est sur le disque.'],
      note: 'Un dessin, pas une capture. Essayé le 29 novembre 2026, sans le chat.', hello: 'bonjour', picture: 'Un éditeur de code\u00a0: les fichiers d’un dossier, une page de code en couleurs et un terminal' },
    asks: { title: 'Ce qu’il faut à chaque application', rows: [['Electron', 'Rien à changer\u00a0: Unbound l’ouvre depuis son dossier. macOS d’abord.'], ['Tauri 2', 'Sous Windows, changez le moteur d’exécution, puis recompilez. Un seul petit programme essayé pour l’instant.'], ['WebView2', 'Sous Windows, indiquez à l’application où se trouve Unbound. Elle n’est pas modifiée. Deux petits programmes essayés.'], ['CEF', 'Sous Windows, mettez la bibliothèque d’Unbound à la place de <code>libcef.dll</code>. Essayé avec OBS Studio.']] },
    limits: { title: 'Les limites aujourd’hui', rows: ['La mémoire n’est pas encore meilleure. Dans la configuration ordinaire, Code - OSS prenait 1\u202f566\u00a0Mo avec Unbound, et VS Code 976\u00a0Mo avec Electron. Fin novembre 2026, sur un Mac M1 Pro.', 'Peu d’applications ont été essayées. La vôtre peut demander du travail, ou ne pas démarrer.', 'Unbound Browser n’applique pas la politique de sécurité (CSP) d’une page, et les processus des pages ne sont pas isolés par le système. Ne vous en servez pas pour ce qui doit rester secret.'] },
    stream: { name: 'Essayé aussi\u00a0: OBS Studio', say: 'OBS affiche des pages web avec CEF. Voici la même scène, avec une page dedans, dessinée par le CEF d’OBS, puis par Unbound.', sides: ['Avec CEF', 'Avec Unbound'], rows: [['Mémoire vive (privée)', 321, 247, 'Mo'], ['Mémoire graphique', 65, 80, 'Mo'], ['Processus', 7, 3, '']],
      note: 'Mesuré le 12\u00a0décembre\u00a02026 sous Windows 11, OBS compris, deux essais gardés sur trois. La mémoire graphique, elle, augmente.' },
  },
}
