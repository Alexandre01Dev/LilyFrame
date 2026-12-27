// What was tried with Unbound, and what is missing. Sources: docs/electron-compat.md (series 1, late November 2026) and
// docs/cef-runtime.md (12 December 2026). A figure that goes the wrong way is shown like the others.
export const strings = {
  en: {
    title: 'Tried on real applications.',
    code: { name: 'Code - OSS', say: 'The free version of VS Code, on macOS. Pick what you want to see it do.', steps: ['Open', 'Edit', 'Use the terminal', 'Save'],
      done: ['The folder is open and the file is coloured.', 'A line is written and the colours follow.', 'A real shell answers.', 'The file is on the disk.'],
      note: 'A drawing, not a capture. Tried on 29 November 2026, without the chat.', picture: 'A code editor: the files of a folder, a coloured page of code and a terminal' },
    stream: { name: 'Beside Electron: OBS Studio', say: 'OBS shows web pages with CEF. The same scene with one web page in it, drawn by OBS’s own CEF, then by Unbound.', sides: ['With CEF', 'With Unbound'], rows: [['Processor memory', 321, 247, 'MB'], ['Graphics memory', 65, 80, 'MB'], ['Processes', 7, 3, '']],
      note: 'OBS included. Windows 11, 12 December 2026. Processor memory is private memory. Graphics memory goes up.' },
    asks: { title: 'What each family asks', rows: [['Electron', 'The application as it is, from its folder. macOS first.'], ['Tauri', 'Change the runtime, then build again. Windows.'], ['WebView2 and CEF', 'Replace the library by hand. Windows, very few programs tried.']] },
    limits: { title: 'What is not there yet', rows: ['In the ordinary setup, VS Code takes more memory with Unbound than with Electron: 1,566 MB against 976, on macOS, in late November 2026.', 'Few applications have been tried. Yours may need work, or may not start.', 'Unbound Browser does not enforce a page’s security policy (CSP), and page processes are not isolated by the system. Do not use it for what must stay secret.'] },
  },
  fr: {
    title: 'Essayé sur de vraies applications.',
    code: { name: 'Code - OSS', say: 'La version libre de VS Code, sur macOS. Choisissez ce que vous voulez lui voir faire.', steps: ['Ouvrir', 'Écrire', 'Lancer le terminal', 'Enregistrer'],
      done: ['Le dossier est ouvert, le fichier est en couleurs.', 'Une ligne s’écrit, et les couleurs suivent.', 'Un vrai terminal répond.', 'Le fichier est sur le disque.'],
      note: 'Un dessin, pas une capture. Essayé le 29 novembre 2026, sans le chat.', picture: 'Un éditeur de code\u00a0: les fichiers d’un dossier, une page de code en couleurs et un terminal' },
    stream: { name: 'En complément : OBS Studio', say: 'OBS affiche des pages web avec CEF. La même scène avec une page web dedans, dessinée par le CEF d’OBS, puis par Unbound.', sides: ['Avec CEF', 'Avec Unbound'], rows: [['Mémoire du processeur', 321, 247, 'Mo'], ['Mémoire graphique', 65, 80, 'Mo'], ['Processus', 7, 3, '']],
      note: 'OBS compris. Windows 11, 12 décembre 2026. La mémoire du processeur est la mémoire privée. La mémoire graphique, elle, augmente.' },
    asks: { title: 'Ce que chaque famille demande', rows: [['Electron', 'L’application telle quelle, depuis son dossier. macOS d’abord.'], ['Tauri', 'Changer le moteur d’exécution, puis recompiler. Windows.'], ['WebView2 et CEF', 'Remplacer la bibliothèque à la main. Windows, très peu de programmes essayés.']] },
    limits: { title: 'Ce qui ne va pas encore', rows: ['Dans la configuration ordinaire, VS Code prend plus de mémoire avec Unbound qu’avec Electron\u00a0: 1\u202f566 Mo contre 976, sur macOS, fin novembre 2026.', 'Peu d’applications ont été essayées. La vôtre peut demander du travail, ou ne pas démarrer.', 'Unbound Browser n’applique pas la politique de sécurité (CSP) d’une page, et les processus des pages ne sont pas isolés par le système. Ne vous en servez pas pour ce qui doit rester secret.'] },
  },
}
