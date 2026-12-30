// What Unbound does on real applications. Every fact is in docs/ (the lines of 27 December 2026):
// - Code - OSS, the 7 checks of 29 November 2026 on macOS: electron-compat.md 2090-2123. The folder in the Explorer: 23, 1981. A terminal
//   running `ls`, lines typed in a file: 2253. Its main process in Node, its windows drawn by LilyFrame, no Chromium: 3-7.
// - Electron: electron-compat.md 78-92 (the command, in place of `electron .`), macOS first: 24. The files: native/unbound-electron/examples/hello.
// - Tauri 2: tauri-compat.md 27-40 (Cargo.toml and the type), Windows: 17. The files: native/unbound-tauri/examples/hello.
// - WebView2: webview2-runtime.md 11-25 (the variable, the folder, froglight.exe inside it).
// - CEF: cef-runtime.md 240-250 (the files as OBS loads them, its own library kept as libcef.cef127.dll).
// - OBS Studio 31.1.2: cef-runtime.md 193 and 266-271 (247 MB instead of 321, 3 processes instead of 7, 12 December 2026); Windows 11: webview2-runtime.md 99.
// The editor and the scene of OBS are drawn for this page. Memory of Code - OSS: never here, nothing in the picture speaks of weight.
export const strings = {
  en: {
    title: 'Tried on real applications.',
    code: { name: 'Code - OSS', say: 'The free version of VS Code, on macOS. The window stays the same. What draws it changes.', steps: ['Open', 'Write', 'Use the terminal', 'Save'],
      done: ['The folder is open, the code is in colour.', 'A line goes into the file.', 'A real terminal answers.', 'The file is on the disk.'],
      old: ['Chromium', 'used to draw it'], now: [['LilyFrame', 'draws the window'], ['V8', 'runs its JavaScript']],
      note: 'Tried on 29 November 2026. The editor is drawn for this page.', picture: 'A code editor: the files of a folder, a page of code in colour and a terminal' },
    asks: { title: 'What each app needs', say: 'In pink, what changes. The rest stays as it is.', pick: 'The kind of app', families: {
      electron: ['Electron', 'Nothing to change in its code: one command opens its folder.', 'macOS first'],
      tauri: ['Tauri 2', 'Change the runtime: two lines in Cargo.toml, two in main.rs. Then build again.', 'Windows'],
      webview2: ['WebView2', 'On Windows, point the app to the separate WebView2 runtime. The general launcher can detect WebView2 but cannot start it.', 'Windows'],
      cef: ['CEF', 'CEF is the Chromium that some programs carry. Unbound’s library takes the place of <code>libcef.dll</code>.', 'Windows, with OBS Studio'] } },
    stream: { name: 'OBS Studio, lighter', say: 'The chat and the alert are a web page, laid over the game. OBS draws it with CEF. Here, Unbound takes its place.', sides: ['With Unbound', 'With CEF'], unit: 'MB', many: 'processes',
      note: 'One web page in the scene. Private memory, OBS included, measured on 12 December 2026 on Windows 11. The scene is drawn for this page.', picture: 'The window of OBS Studio: a game, and over it a chat and an alert that are a web page',
      docks: ['Scenes', 'Sources', 'Audio Mixer', 'Controls'], scenes: ['Pond at night', 'Break'], sources: ['Chat and alert', 'Game'], sound: ['Game', 'Microphone'], buttons: ['Start Streaming', 'Start Recording'], menu: ['File', 'Edit', 'View', 'Docks', 'Tools', 'Help'],
      chat: [['Mint', 'So many flies!'], ['Moss', 'Go, go, go!'], ['Lily', 'What a jump'], ['Dew', 'Look at the moon']], alert: ['Dew follows you', 'Welcome to the pond'] },
  },
  fr: {
    title: 'Essayé sur de vraies applications.',
    code: { name: 'Code - OSS', say: 'La version libre de VS Code, sur macOS. La fenêtre reste la même. Ce qui la dessine change.', steps: ['Ouvrir', 'Écrire', 'Lancer le terminal', 'Enregistrer'],
      done: ['Le dossier est ouvert, le code en couleurs.', 'Une ligne entre dans le fichier.', 'Un vrai terminal répond.', 'Le fichier est sur le disque.'],
      old: ['Chromium', 'la dessinait'], now: [['LilyFrame', 'dessine la fenêtre'], ['V8', 'exécute son JavaScript']],
      note: 'Essayé le 29\u00a0novembre\u00a02026. L’éditeur est dessiné pour cette page.', picture: 'Un éditeur de code\u00a0: les fichiers d’un dossier, une page de code en couleurs et un terminal' },
    asks: { title: 'Ce qu’il faut à chaque application', say: 'En rose, ce qui change. Le reste ne bouge pas.', pick: 'Le genre d’application', families: {
      electron: ['Electron', 'Rien à changer dans son code\u00a0: une commande ouvre son dossier.', 'macOS d’abord'],
      tauri: ['Tauri 2', 'Changez le moteur d’exécution\u00a0: deux lignes dans Cargo.toml, deux dans main.rs. Puis recompilez.', 'Windows'],
      webview2: ['WebView2', 'Sous Windows, indiquez à l’application le dossier du moteur WebView2 séparé. Le lanceur général détecte WebView2 sans pouvoir le démarrer.', 'Windows'],
      cef: ['CEF', 'CEF est le Chromium que certains logiciels embarquent. La bibliothèque d’Unbound prend la place de <code>libcef.dll</code>.', 'Windows, avec OBS Studio'] } },
    stream: { name: 'OBS Studio, allégé', say: 'Le chat et l’alerte sont une page web, posée sur le jeu. OBS la dessine avec CEF. Ici, Unbound prend sa place.', sides: ['Avec Unbound', 'Avec CEF'], unit: 'Mo', many: 'processus',
      note: 'Une page web dans la scène. Mémoire privée, OBS compris, mesurée le 12\u00a0décembre\u00a02026 sous Windows 11. La scène est dessinée pour cette page.', picture: 'La fenêtre d’OBS Studio\u00a0: un jeu, et par-dessus un chat et une alerte qui sont une page web',
      docks: ['Scènes', 'Sources', 'Mixeur audio', 'Commandes'], scenes: ['L’étang, la nuit', 'Pause'], sources: ['Chat et alerte', 'Jeu'], sound: ['Jeu', 'Micro'], buttons: ['Commencer le streaming', 'Commencer l’enregistrement'], menu: ['Fichier', 'Édition', 'Affichage', 'Docks', 'Outils', 'Aide'],
      chat: [['Mint', 'Des mouches\u00a0!'], ['Moss', 'Allez, allez\u00a0!'], ['Lily', 'Quel saut'], ['Dew', 'Regardez la lune']], alert: ['Dew vous suit', 'Bienvenue à l’étang'] },
  },
}
/** The memory in MB, then the processes: Unbound, CEF. */
export const OBS = { memory: [247, 321], processes: [3, 7] }

/** What one finds in the folder of an app of each kind, and what stands beside it. `*` before a name or a line: this is what changes; `>`: one step further in; `~`: what it stands in for. */
export const PROJECTS = {
  electron: { on: 'mac', at: 'my-electron-app', files: ['index.html', 'main.js', 'package.json', 'preload.js'],
    beside: { kind: 'term', at: 'Terminal', lines: ['~electron .', '*sh .frog/packages/unbound_electron/cli/unbound-electron .'] } },
  tauri: { on: 'win', at: 'my-tauri-app', files: ['dist/', 'src/', '*>main.rs', 'build.rs', '*Cargo.toml', 'tauri.conf.json'],
    beside: { kind: 'code', at: 'my-tauri-app', lines: ['=Cargo.toml', '*tauri = { version = "2.13", default-features = false, features = ["custom-protocol"] }', '*tauri-runtime-froglight = { path = "…/native/unbound-tauri" }', '=src/main.rs', '*type Runtime = tauri_runtime_froglight::FrogRuntime<tauri::EventLoopMessage>;', '*tauri::Builder::<Runtime>::new()', '    .invoke_handler(tauri::generate_handler![greet])', '    .run(tauri::generate_context!())'] } },
  webview2: { on: 'win', at: 'C:\\…', files: ['app.exe', '*wv2-runtime/', '*>EBWebView\\x64\\EmbeddedBrowserWebView.dll', '*>froglight.exe'],
    beside: { kind: 'term', at: 'PowerShell', lines: ['*$env:WEBVIEW2_BROWSER_EXECUTABLE_FOLDER = "C:\\…\\wv2-runtime"', '& "C:\\…\\app.exe"'] } },
  cef: { on: 'win', at: 'obs-plugins\\64bit', files: ['*froglight/', 'libcef.cef127.dll', '*libcef.dll', 'obs-browser.dll', 'obs-browser-page.exe'],
    beside: { kind: 'files', at: 'froglight', files: ['*Engine.dll', '*froglight.exe', '*libwinpthread-1.dll', '*lilyframe_jsbridge.dll'] } },
}
