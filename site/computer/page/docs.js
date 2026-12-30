import { inlineType, paint, typeOf } from '../../documentation/shell/parts/paint.js'
import { address, bar } from './bar.js'
import { files } from './samples.js'

const lang = document.documentElement.lang
const t = (fr, en) => lang === 'fr' ? fr : en
const chapters = [
  ['start',t('Premiers pas','First steps')],
  ['tools','Frog Tools'],
  ['detect',t('API de détection','Detection API')],
  ['electron','Electron & IPC'],
  ['hosts',t('Autres applications','Other apps')],
  ['browser',t('Web et JavaScript','Web and JavaScript')],
  ['automation',t('Automatisation et IA','Automation and AI')],
  ['scalpel','Scalpel'],
  ['checks',t('Valider un portage','Validate a port')],
  ['licence',t('Licence et tarif','Licensing and pricing')]
]
const topic = new URLSearchParams(location.search).get('topic')
const index = Math.max(0, chapters.findIndex(([id]) => id === topic))
const docs = id => address('docs', lang) + '&topic=' + id
const site = path => '../../docs/' + lang + '/' + path + '.html'
const article = document.querySelector('.manual article')
const make = (name, parent, text) => {
  const node = document.createElement(name)
  if (text) node.textContent = text
  parent.append(node)
  return node
}
bar(document.querySelector('.site-bar'), document.querySelector('.site-foot'), {lang, home:'../../home/'})
chapters.forEach(([id, title], i) => {
  const a = make('a', document.querySelector('.chapters div'), title)
  a.href = docs(id)
  if (i === index) a.setAttribute('aria-current','page')
})
// On a small screen, put the lesson before the expanded list of chapters.
const sections = document.querySelector('.chapters div')
sections.id = 'manual-topics'
const showTopics = make('button', sections.parentNode, chapters[index][1])
showTopics.className = 'topic-toggle'
showTopics.type = 'button'
showTopics.setAttribute('aria-controls', sections.id)
showTopics.setAttribute('aria-expanded', 'false')
showTopics.setAttribute('aria-label', t('Sommaire, ', 'Contents, ') + chapters[index][1])
sections.before(showTopics)
showTopics.onclick = () => showTopics.setAttribute('aria-expanded', String(showTopics.getAttribute('aria-expanded') !== 'true'))
function intro(title, text) {
  document.title = title + ' | Unbound'
  make('small', article, 'Unbound  /  '+chapters[index][1])
  make('h1', article, title)
  make('p', article, text)
}
function heading(id, title) {
  const h = make('h2', article)
  h.id = id
  make('a',h,title).href = '#'+id
}
// Inline code is marked in the translation or recognised by its API spelling.
function prose(tag, fr, en) {
  const block = make(tag, article)
  const pattern = /(`[^`]+`|\b(?:[a-zA-Z]+\.)+[a-zA-Z]+(?:\(\))?|\b(?:BrowserWindow|ipcMain|ipcRenderer|loadFile|toHaveText|CHROME_PATH|FrogRuntime|unbound-tauri|tauri-runtime-froglight|unbound-chromium|unbound-browser|unbound-web|webview2-shim|cef-shim|detect\(target\))\b|--[a-zA-Z][\w-]*)/g
  t(fr, en).split(pattern).forEach((part, i) => {
    if (!(i % 2)) return block.append(part)
    const raw = part.replace(/^`|`$/g,'')
    const inline = make('code', block, raw)
    const type = inlineType(raw)
    if (type) inline.innerHTML = paint(raw, type)
  })
}
const p = (fr,en) => prose('p', fr, en)
const hint = (fr,en) => prose('aside', fr, en)
function link(url, label, cls='') {
  const a = make('a',article,label)
  a.href = url
  a.className = 'jump '+cls
}
const languages = {sh:'Shell', js:'JavaScript', cjs:'JavaScript', json:'JSON', html:'HTML', flet:'Froglet', rs:'Rust', pad:'Froglet'}
function code(label, text=files[label], type=typeOf(label), parent=article) {
  const figure = make('figure', parent)
  figure.className = 'snippet'
  const caption = make('figcaption',figure)
  const name = make('span', caption, label)
  if (type === 'sh') name.className = 'prompt'
  if (languages[type] && !['sh','rs'].includes(type)) make('small', caption, languages[type])
  const button = make('button',caption,t('Copier','Copy'))
  button.type = 'button'
  button.setAttribute('aria-label',t('Copier le code de ','Copy code for ')+label)
  const pre = make('pre',figure)
  pre.tabIndex = 0
  const source = make('code',pre)
  source.dataset.language = type
  source.innerHTML = paint(text, type)
  // Copy the original program, even when the browser has wrapped a long command.
  if (source.textContent !== text) source.textContent = text
  const status = make('span', figure)
  status.className = 'copy-status'
  status.setAttribute('role','status')
  let timer
  button.onclick = async () => {
    try {
      await navigator.clipboard.writeText(text)
      button.textContent = t('Copié','Copied')
      status.textContent = t('Code copié','Code copied')
    } catch {
      pre.focus({preventScroll:true})
      const selection = getSelection()
      const range = document.createRange()
      range.selectNodeContents(source)
      selection.removeAllRanges()
      selection.addRange(range)
      button.textContent = t('Sélectionné','Selected')
      status.textContent = t('Code sélectionné. Copiez la sélection.','Code selected. Copy the selection.')
    }
    clearTimeout(timer)
    timer = setTimeout(() => {
      button.textContent = t('Copier','Copy')
      status.textContent = ''
    }, 2200)
  }
}
// An alternative for readers working from LilyFrame's source tree.
function fromSource(command) {
  const details = make('details', article)
  make('summary', details, t('Depuis les sources de LilyFrame avec Node.js','From the LilyFrame source tree with Node.js'))
  make('p', details, t('Exécutez cette commande à la racine du dépôt LilyFrame avec Node.js 22.15 ou plus récent.','Run this from the LilyFrame repository root with Node.js 22.15 or later.'))
  if (command.includes('unbound-electron.js') || command.includes('unbound-chromium.js')) {
    make('p', details, t('Sur Mac, remplacez /path/to/kit par le dossier du kit FrogLight. Si la commande utilise StockDesk, placez ce dossier à la racine du dépôt.','On macOS, replace /path/to/kit with your FrogLight kit folder. If the command uses StockDesk, place that folder at the repository root.'))
    command = 'export LILY_KIT_LIGHT="/path/to/kit"\nexport UNBOUND_ELECTRON_FROGLIGHT="$LILY_KIT_LIGHT/froglight"\nexport FROG_ENGINE="$LILY_KIT_LIGHT/Engine.dylib"\nexport FROG_JSBRIDGE="$LILY_KIT_LIGHT/v8/lilyframe_jsbridge.dylib"\n' + command
  }
  code('Terminal',command,'sh',details)
}
// Render the same example as the code below. Only the presentation differs.
function stockExample() {
  const figure = make('figure', article)
  const title = t('Quantité manquante', 'Stock shortfall')
  const caption = make('figcaption', figure, title)
  const reset = make('button', caption, t('Remettre à 36', 'Reset to 36'))
  reset.type = 'button'
  const frame = make('iframe', figure)
  frame.className = 'stock-example'
  frame.title = title
  frame.setAttribute('sandbox', 'allow-scripts')
  const render = () => {
    frame.srcdoc = files['orders/index.html'].replace('<meta charset="utf-8">', `<meta charset="utf-8">
      <style>
        body { margin: 0; padding: 14px; display: flex; flex-wrap: wrap; align-items: center; gap: 12px 20px; color: #eff7f2; font: 18px/1.35 system-ui, sans-serif }
        label { display: flex; gap: 8px; align-items: center }
        input, button { font: inherit; border: 0; border-radius: 8px; padding: 10px 12px; box-sizing: border-box }
        input { width: 5em; background: #e2f5ef; color: #07161b }
        button { cursor: pointer; background: #a6f1c0; color: #07161b }
        :focus-visible { outline: 3px solid #f78bb6; outline-offset: 3px }
        #gap { color: #a6f1c0; font-weight: bold; overflow-wrap: anywhere }
      </style>`)
  }
  reset.addEventListener('click', render)
  render()
}
function fields(rows) {
  const list = make('dl',article)
  for(const [name,fr,en] of rows){
    make('dt',list,name)
    make('dd',list,t(fr,en))
  }
}
const terminal = text => code('Terminal', text, 'sh')
const articles = {
  start() {
    intro(t('Partir de votre application','Start with your app'),t('Une application Electron, un exécutable Tauri et une page web ne se lancent pas de la même façon. Commencez par identifier ce qui crée la fenêtre et ce qui dessine son contenu.','An Electron app, a Tauri binary and a web page need different starting points. Identify what creates the window and what draws its contents.'))
    link(docs('tools'), t('Installer Unbound avec Frog Tools', 'Install Unbound with Frog Tools'), 'tool-entry')
    link(docs('automation')+'#try', t('Essayer un premier calcul sans installation', 'Try a calculation without installing anything'))
    heading('choose',t('Que possédez-vous ?','What do you have?'))
    link(docs('electron'),t('Les sources d’une application Electron','Source code for an Electron app'))
    link(docs('hosts'),t('Un projet Tauri, WebView2 ou CEF','A Tauri, WebView2 or CEF project'))
    link(docs('browser'),t('Une page web à afficher ou à importer','A web page to display or import'))
    link(docs('automation'),t('Un parcours à automatiser','A workflow to automate'))
    heading('inspect',t('Inspecter un paquet local','Inspect a local package'))
    p('Depuis la racine des sources de LilyFrame, avec Node.js 22.15 ou plus récent, remplacez MyApp.app par votre dossier, votre exécutable ou votre paquet macOS. Cette commande lit ses fichiers sans lancer le programme.','From the LilyFrame source root, with Node.js 22.15 or later, replace MyApp.app with your directory, executable or macOS bundle. This command reads its files without running the program.')
    terminal('node native/unbound/bin/unbound.js ./MyApp.app --detect-only')
    p('Repérez le moteur, le module proposé et les indices qui motivent la décision. Pour un projet Electron en sources, utilisez directement le lanceur Electron. Le détecteur recherche les indices d’une application distribuée.','Look for the engine, proposed adapter and supporting evidence. For an Electron source project, use the Electron launcher directly. Detection looks for markers of a packaged app.')
    heading('open',t('Ouvrir une première fenêtre','Open a first window'))
    p('Pour une application Electron de confiance dont les fichiers sont accessibles et le module disponible, retirez l’option de diagnostic. Node exécute le processus principal et FrogLight ouvre les fenêtres. Vérifiez le chargement, le premier clic et la fermeture.','For a trusted Electron application with accessible files and a ready adapter, remove the diagnostic flag. Node runs the main process and FrogLight opens the windows. Check loading, the first click and closing.')
    terminal('node native/unbound/bin/unbound.js ./MyApp.app')
    hint('Unbound évolue encore. Un moteur reconnu ne garantit ni la prise en charge de toutes ses API ni la compatibilité des modules natifs. Utilisez des données de test.','Unbound is experimental. Recognising an engine does not guarantee complete API coverage or compatibility with native modules. Use test data.')
  },
  tools() {
    intro(t('Lancer Unbound avec Frog','Run Unbound with Frog'), t('Identifiez le moteur de l’application Desk sans l’ouvrir. Utilisez ensuite le même outil pour la lancer.','Find out which engine the Desk app uses without opening it. Then launch it with the same tool.'))
    const kit = make('div', article)
    kit.className = 'kit'
    const download = make('a', kit, t('Télécharger l’exemple','Download the example'))
    download.href = './downloads/Unbound-Frog.zip'
    download.download = 'Unbound-Frog.zip'
    make('span', kit, 'macOS · Apple Silicon · Unbound CLI 0.1.0')

    heading('install',t('Installer l’outil du projet','Install the project tool'))
    p("Utilisez le CLI natif Froglet avec Frog Tools et Node.js 22.15 ou plus récent. Placez-vous dans le dossier contenant l’archive décompressée. Avec la version de développement B17, indiquez aussi la racine des sources de Froglet dans `FROG_REPO_ROOT` et installez les outils de compilation de macOS.","Use the native Froglet CLI with Frog Tools and Node.js 22.15 or later. Start in the directory containing the extracted folder. For development build B17, also set `FROG_REPO_ROOT` to the Froglet source root and install the macOS command line tools.")
    terminal("cd Unbound-Frog/example\nshasum -a 256 ../registry/packages/frogengine.unbound/0.1.0.zip")
    hint("Pour ce kit, vérifiez l’empreinte `5850f2503c0654b9c6e5ddd978dc7ea02e520fd6d762393ccfb18f12134c85be`. Examinez le paquet avant de l’autoriser. Il exécute du code natif avec les droits de votre compte.","For this kit, check the digest against `5850f2503c0654b9c6e5ddd978dc7ea02e520fd6d762393ccfb18f12134c85be`. Inspect the package before approving it. Its native code runs with your account’s permissions.")
    terminal("frog install --registry ../registry --allow-capability ffi --allow-native-tool frogengine.unbound")
    p('`project.pad` déclare l’outil. `frog.lock` en fixe la version. Frog le charge depuis le dossier `registry` fourni dans l’archive.','`project.pad` declares the tool. `frog.lock` pins its version. Frog loads it from the `registry` folder in the download.')
    p("B17 exige les deux autorisations. `--allow-capability ffi` permet l’appel natif et `--allow-native-tool` nomme l’outil autorisé. Si vous avez omis l’une d’elles, vérifiez le paquet puis reprenez la commande complète.","B17 requires both permissions. `--allow-capability ffi` enables native calls and `--allow-native-tool` names the approved tool. If you omitted either, verify the package and retry the full command.")

    heading('detect',t('Reconnaître Desk','Identify Desk'))
    p('Restez dans `example`. Après `frog x`, indiquez le nom de l’outil, puis l’action et le dossier à examiner.','Stay in `example`. After `frog x`, enter the tool name, the action and the folder to inspect.')
    terminal('frog x unbound detect Desk --json')
    p('Repérez ces deux champs dans le résultat.','Look for these two fields in the output.')
    code(t('Extrait du résultat','Output excerpt'), '  "engine": "electron",\n  "ready": true', 'json')
    p('Unbound a reconnu Electron et trouvé les fichiers de démarrage. `ready` décrit le contenu du dossier. Le lancement dépend aussi de votre installation.','Unbound recognised Electron and found the startup files. `ready` describes the folder. Launching the app also depends on your local setup.')
    p('Remplacez `Desk` par `Missing`. Le champ `can` passe à `false` et la commande renvoie le code `1`. Remettez `Desk` et relancez-la.','Replace `Desk` with `Missing`. The `can` field changes to `false` and the command exits with code `1`. Change it back to `Desk` and try again.')

    heading('test',t('Vérifier l’installation','Check the installation'))
    terminal('frog x --list\nfrog x unbound test')
    p('La première commande liste les outils disponibles. La seconde lance les tests fournis. Sur macOS, 11 tests réussissent et celui réservé à Windows est ignoré.','The first command lists available tools. The second runs the bundled tests. On macOS, 11 tests pass and the Windows-only test is skipped.')
    p('Unbound appelle Node.js en interne. Vous n’avez aucun script JavaScript à écrire. Si Node.js est introuvable, vérifiez `/opt/homebrew/bin/node` ou `/usr/local/bin/node`.','Unbound uses Node.js internally. You can run these commands without writing JavaScript. If the tool cannot find Node.js, check `/opt/homebrew/bin/node` or `/usr/local/bin/node`.')

    heading('launch',t('Lancer l’exemple Electron','Run the Electron example'))
    p('Utilisez un kit FrogLight compatible. Remplacez `/path/to/kit` par le dossier qui contient `froglight`, `Engine.dylib` et `v8/lilyframe_jsbridge.dylib`. Le kit est fourni séparément.','Use a compatible FrogLight kit, supplied separately. Replace `/path/to/kit` with the folder containing `froglight`, `Engine.dylib` and `v8/lilyframe_jsbridge.dylib`.')
    terminal('export LILY_KIT_LIGHT="/path/to/kit"\nfrog x unbound electron Desk/resources/app "two words" 42')
    p('Cette application affiche ses arguments dans le terminal, puis se ferme. Les guillemets gardent les deux mots ensemble.','This app prints its arguments in the terminal and exits. The quotes keep the two words together.')
    code(t('Résultat','Output'), 'Desk is ready\n["two words","42"]', 'answer')
    p("Pour ouvrir une fenêtre, chargez la page fournie. Fermez la fenêtre pour revenir au terminal. Le fichier README du kit contient aussi une commande qui charge la page en arrière-plan et se termine seule.","To see a window, open the included page. Close it to return to the terminal. The kit README also shows how to load the page in the background and exit automatically.")
    terminal('frog x unbound chromium hello.html')

    heading('global',t('Utiliser Unbound hors du projet','Use Unbound outside the project'))
    p("Cette installation facultative ajoute l’outil au profil actif. Depuis `example`, remontez d’un dossier. Réservez les autorisations au même paquet vérifié.","This optional installation adds the tool to the active profile. From `example`, move up one directory. Grant these permissions only for the same verified package.")
    terminal("cd ..\nfrog tool install frogengine.unbound --registry \"$PWD/registry\" --allow-capability ffi --allow-native-tool frogengine.unbound\nfrog tool list --json\nfrog x unbound detect example/Desk --json")
    p("Sur B17, vous pouvez remplacer la commande d’installation précédente par cette forme courte, depuis `Unbound-Frog`. Utilisez une seule des deux formes.","On B17 you can substitute this short form for the installation command above. Run it from `Unbound-Frog`. Choose just one form.")
    terminal("frog tools install unbound --registry \"$PWD/registry\" --allow-capability ffi --allow-native-tool frogengine.unbound")
    p("Si `~/.frog/bin` figure déjà dans votre chemin de recherche, `unbound detect example/Desk --json` utilise le lanceur du profil. Retirez l’outil du profil et vérifiez la liste. La version déclarée dans le projet reste disponible.","If `~/.frog/bin` is already on your search path, `unbound detect example/Desk --json` uses the profile launcher. Remove the profile tool and check the list. The project keeps its own version.")
    terminal("frog tool uninstall frogengine.unbound\nfrog tool list --json")
  },
  detect() {
    intro(t('Lire le diagnostic','Read the diagnostic'),t('Pour préparer un portage en série, collectez les indices de chaque paquet et classez les cas qui demandent un essai manuel.','To plan a migration, collect the evidence for each package and identify cases that need manual testing.'))
    link(docs('tools')+'#install',t('Installer Frog Tools et préparer le projet','Set up the project with Frog Tools'))
    p('Dans le projet, remplacez les deux chemins par ceux de vos applications. L’option `--json` permet de lire les champs séparément.','In the project, substitute the paths to your two apps. Use `--json` to read individual fields.')
    terminal('frog x unbound detect ./A.app ./B.app --json')
    fromSource('node native/unbound/bin/unbound-detect.js ./A.app ./B.app --json')
    p('Une cible produit un objet JSON. Plusieurs cibles donnent un tableau dans le même ordre. Le code de sortie décrit l’ensemble.','One target produces a JSON object. Multiple targets produce an array in input order. The exit code describes the batch.')
    fields([['0','Tous les modules sont marqués prêts. Pour Tauri, une reconstruction reste nécessaire.','All adapters are marked ready. Tauri still needs a rebuild.'],['1','Au moins une cible est introuvable ou sans piste de prise en charge.','At least one target is missing or has no supported path.'],['2','Une cible dispose d’une piste, mais le module requis manque ou ne traite pas ce cas.','A target has a possible path, but the adapter is unavailable or cannot handle this case.']])
    heading('node',t('Depuis Node.js','From Node.js'))
    p('Placez ce fichier à la racine du dépôt LilyFrame. Le module CommonJS fait partie des sources internes. Conservez la révision utilisée pour que le diagnostic soit reproductible.','Save this file in the LilyFrame repository root. This CommonJS module is internal. Record your source revision so you can reproduce the diagnosis.')
    code('check.cjs')
    terminal('node check.cjs ./MyApp.app')
    heading('report',t('Contrat de detect(target)','Contract of detect(target)'))
    fields([
      ['target, dir, main','Chemin fourni, dossier résolu et exécutable principal si identifié.','Supplied path, resolved directory and main executable if found.'],
      ['engine, flavor, version','Famille détectée, variante et version si disponibles. La famille none signale une absence de correspondance.','Detected family, variant and version when available. The family none means no match.'],
      ['can, ready','Une voie existe. Son module est disponible dans cette copie. Lisez aussi les étapes requises.','A path exists. Its adapter is available in this checkout. Read the required steps as well.'],
      ['backend, then','Module proposé et marche à suivre, si connus.','Suggested adapter and next steps, if known.'],
      ['why, evidence','Motif et indices relevés. Une cible absente peut ne fournir que ces diagnostics et les champs essentiels.','Reason and supporting evidence. Missing targets may return only diagnostics and core fields.'],
      ['describe(report)','Retourne une chaîne lisible. Pour automatiser un tri, lisez les champs de l’objet.','Returns a readable string. For automated decisions use the object fields.']
    ])
    p('Retirez les chemins locaux avant de partager un rapport. Pour vérifier le détecteur, les tests du dépôt créent leurs propres dossiers temporaires.','Remove local paths before sharing reports. The repository tests create temporary directories to exercise detection.')
    terminal('frog x unbound test')
    fromSource('node --test native/unbound/test/*.test.cjs')
  },
  electron() {
    intro(t('Lire le stock depuis une fenêtre','Read stock from a window'),t('Le bouton demande une quantité au processus principal. La page n’accède qu’à une fonction. Le processus garde la logique du dépôt et renvoie 36.','A button requests a quantity from the main process. The page sees one function. The process owns the warehouse logic and returns 36.'))
    p("Créez un dossier `StockDesk` dans le projet où vous avez installé Unbound. Gardez le dossier `Desk` fourni intact. Le lanceur utilise Node.js, FrogLight, son moteur et le pont JavaScript.","Create `StockDesk` in the project where you installed Unbound. Keep the supplied `Desk` directory intact. The launcher uses Node.js, FrogLight, its engine and the JavaScript bridge.")
    link(docs('tools')+'#launch',t('Configurer FrogLight et essayer Desk','Set up FrogLight and try Desk'))
    fromSource('node native/unbound-electron/bin/unbound-electron.js native/unbound-electron/examples/hello')
    hint('Si le lanceur signale un pont trop ancien, utilisez le lanceur et les bibliothèques de la même distribution ou reconstruisez-les ensemble.','If the launcher reports an old bridge, use the launcher and libraries from the same distribution or rebuild them together.')
    heading('main',t('Créer la fenêtre','Create the window'))
    code('StockDesk/package.json')
    code('StockDesk/main.js')
    p('app.whenReady() attend le démarrage. BrowserWindow crée la fenêtre. loadFile ouvre la page du projet. ipcMain.handle associe un nom à une fonction qui vérifie la fenêtre émettrice.','app.whenReady() waits for startup. BrowserWindow creates the window. loadFile opens the local page. ipcMain.handle associates a name with a function that checks the sending window.')
    heading('bridge',t('Limiter les appels à une fonction','Expose one operation'))
    code('StockDesk/preload.js')
    p('Le script de préchargement expose depot.stock. ipcRenderer.invoke renvoie une promesse. Gardez cette interface étroite et réservez l’exemple aux fichiers locaux de confiance.','The preload exposes depot.stock. ipcRenderer.invoke returns a promise. Keep this interface narrow and use this example only with trusted local files.')
    code('StockDesk/index.html')
    heading('run',t('Vérifier la réponse','Check the response'))
    p('Depuis le dossier qui contient `StockDesk`, utilisez la commande du projet si vous y avez installé Unbound. Pour une installation globale, commencez par `unbound electron`.','Run the project command from the folder containing `StockDesk` if Unbound is installed in that project. For a global install, start with `unbound electron`.')
    terminal('frog x unbound electron ./StockDesk')
    fromSource('node native/unbound-electron/bin/unbound-electron.js ./StockDesk')
    p('Cliquez sur Stock. Le point d’interrogation doit devenir 36. Si la page reste vide, vérifiez le chemin de loadFile et du script de préchargement. Si le clic échoue, comparez le nom du canal dans les deux processus.','Click Stock. The question mark should change to 36. If the page stays blank, check the loadFile and preload paths. If the click fails, compare channel names in both processes.')
    fields([['UNBOUND_ELECTRON_FROGLIGHT','Chemin de l’exécutable FrogLight.','Path to the FrogLight executable.'],['FROG_ENGINE','Bibliothèque du moteur.','Engine library.'],['FROG_JSBRIDGE','Bibliothèque du pont JavaScript compatible avec ce moteur.','JavaScript bridge library compatible with this engine.']])
    link(address('script',lang),t('Explorer la démonstration JavaScript','Explore the JavaScript demo'))
  },
  hosts() {
    intro(t('Choisir un chemin de portage','Choose a porting path'),t('Le point d’intégration dépend de ce qui ouvre la fenêtre. Distinguez l’adaptateur présent dans les sources, les options du lanceur et la compatibilité de votre logiciel.','The integration point depends on what opens the window. Check the source adapter, launcher support and application compatibility separately.'))
    heading('tauri',t('Tauri avec les sources','Tauri from source'))
    p('Une application Tauri conserve son moteur à la compilation. Le détecteur peut indiquer ready pour le module unbound-tauri, puis le lancement du binaire existant s’arrête avec le code 2. Reconstruisez depuis les sources avec tauri-runtime-froglight.','A Tauri app keeps its build-time runtime. The detector can mark unbound-tauri ready while launching the existing binary still stops with code 2. Rebuild from source with tauri-runtime-froglight.')
    p('Dans native/unbound-tauri, examinez les dépendances et la version de Tauri du projet. Désactivez les fonctionnalités par défaut de tauri et choisissez ce constructeur avant d’ajouter vos commandes.','In native/unbound-tauri, check dependencies against your Tauri version. Disable tauri default features and select this builder before registering your commands.')
    code('Rust', 'let builder = tauri::Builder::<\n    tauri_runtime_froglight::FrogRuntime<tauri::EventLoopMessage>\n>::new();', 'rs')
    heading('launcher',t('Quand le programme ouvre Chrome','When the application opens Chrome'))
    p('Un lanceur qui accepte un chemin configurable vers Chrome peut passer une adresse à unbound-chromium. Le mode application et les dimensions initiales ont une traduction. Le protocole DevTools reste hors de ce périmètre et une demande incompatible peut renvoyer le code 3.','A launcher that accepts a configurable Chrome path can pass a URL to unbound-chromium. App mode and initial window size have equivalents. The DevTools protocol is outside this scope and an unsupported request can return code 3.')
    link(docs('tools')+'#launch',t('Configurer le kit FrogLight','Set up the FrogLight kit'))
    p('Depuis `example`, ouvrez `hello.html` dans une fenêtre de 960 par 680. Pour la variante Node.js, copiez aussi cette page à la racine des sources de LilyFrame.','From `example`, open `hello.html` in a 960 by 680 window. For the Node.js version, also copy that page to the root of the LilyFrame source tree.')
    terminal('frog x unbound chromium --app=hello.html --window-size=960,680')
    fromSource('node native/unbound/bin/unbound-chromium.js --app=hello.html --window-size=960,680')
    heading('limits',t('Vérifier les autres cas','Check other cases'))
    fields([['WebView2, CEF','Le lanceur général repère ces moteurs. Les modules webview2-shim et cef-shim y restent marqués indisponibles.','The general launcher recognises these engines. It marks webview2-shim and cef-shim unavailable.'],['NW.js','Le partage de Node et du document dans la même page limite le portage. Le module est annoncé indisponible.','Sharing Node and the document in one page limits migration. The adapter is marked unavailable.'],['Qt WebEngine, Chromium','Le détecteur ne propose pas de remplacement direct du moteur d’un navigateur complet ou de Qt WebEngine.','Detection offers no direct engine replacement for a complete browser or Qt WebEngine.']])
    link(site('reference/native'),t('Intégrer LilyFrame dans une fenêtre existante','Embed LilyFrame in an existing window'))
  },
  browser() {
    intro(t('Ouvrir une page, puis la garder','Open a page, then keep it'),t('Unbound Browser charge la page en direct. Unbound Web crée une application locale à partir d’une page publique et des ressources qu’il peut conserver.','Unbound Browser loads a live page. Unbound Web builds a local app from a public page and the assets it can save.'))
    heading('browser',t('Naviguer en direct','Browse live'))
    p('Avec les commandes Unbound installées sur un Mac Apple Silicon, ouvrez d’abord la page sans ses scripts. Le navigateur natif utilise V8 par défaut. Le mode privé sépare la session du profil habituel.','With the Unbound commands installed on an Apple silicon Mac, start by viewing the page without its scripts. The native browser defaults to V8. Private mode separates the session from the regular profile.')
    p('Les commandes `unbound-browser` et `unbound-web` viennent du paquet séparé `frogengine.unbound_web`. Pour ouvrir la page locale de l’exemple avec Frog Tools, utilisez `frog x unbound chromium hello.html`.','The separate `frogengine.unbound_web` package supplies `unbound-browser` and `unbound-web`. To open the local Frog Tools example, run `frog x unbound chromium hello.html`.')
    link(docs('tools')+'#launch',t('Ouvrir la page de l’exemple','Open the sample page'))
    p('Vérifiez la présence des deux commandes avant de continuer. Les exemples qui suivent nécessitent une connexion Internet et un kit Web complet.','Check that both commands are installed before continuing. The following examples require internet access and a complete Web kit.')
    terminal('unbound-browser --version\nunbound-web --version')
    terminal('unbound-browser https://example.com --private --js none')
    fields([['--js none','Affiche le document sans exécuter les scripts du site. Une interface créée en JavaScript peut rester vide.','Displays the document without running site scripts. A JavaScript-generated interface may remain blank.'],['--js quickjs','Sélectionne QuickJS pour la fenêtre native. Testez les API que la page utilise.','Selects QuickJS for the native window. Check the APIs used by the page.'],['--js v8','Active V8. Utilisez des pages de confiance pour les essais avec scripts.','Enables V8. Use trusted pages when testing scripts.']])
    heading('clone',t('Conserver un écran hors ligne','Keep a screen offline'))
    p('Importez uniquement une page que vous avez le droit de copier. La commande télécharge ses ressources et compile son HTML et son CSS. Le résultat fonctionne hors ligne avec le réseau désactivé. Le clonage désactive les scripts par défaut.','Only import pages you have permission to copy. The command downloads resources and compiles HTML and CSS. The resulting app runs offline with networking disabled. Cloning disables scripts by default.')
    terminal('unbound-web clone https://example.com -o ./Example.app --width 960 --height 680')
    p('Choisissez une destination libre. Contrôlez les ressources signalées comme manquantes, les polices et les images. Les vidéos et les cadres intégrés sont exclus. Un écran qui dépend du serveur peut rester incomplet.','Choose an unused output path. Review reported missing resources, fonts and images. Videos and embedded frames are excluded. Screens that depend on the server may be incomplete.')
    hint('Avec --watch --interval 60, la commande d’import reste active et vérifie la source toutes les 60 secondes. Les valeurs acceptées vont de 10 à 86 400 secondes.','With --watch --interval 60, the import process stays active and checks the source every 60 seconds. Valid intervals range from 10 to 86,400 seconds.')
    link(address('browser',lang)+'#pilot',t('Voir la simulation de l’agent','See the agent simulation'))
    link(address('browser',lang),t('Visiter le navigateur','Explore the browser'))
    link(site('guides/compilation'),t('Compiler une page locale avec FrogLight','Compile a local page with FrogLight'))
  },
  automation() {
    intro(t('Contrôler une commande','Check an order'),t('Il faut 48 capteurs. Vous en avez 36 en stock. Combien en manque-t-il ?', 'You need 48 sensors. You have 36 in stock. How many more do you need?'))
    heading('try',t('Essayer ici','Try it here'))
    p('Cliquez sur Check. Le point d’interrogation devient 12. Remplacez 36 par 55 dans Stock, puis cliquez à nouveau.', 'Click Check. The question mark changes to 12. Change Stock from 36 to 55 and click Check again.')
    stockExample()
    p('Il ne manque plus rien. Le calcul donne 0 même si vous avez 7 capteurs de plus que prévu. Essayez maintenant 47.', 'You have 7 sensors to spare, so the shortfall is 0. Now try 47.')
    link('../../invisible/?lang='+lang,t('Voir le navigateur invisible','See the invisible browser'))
    hint('Les démonstrations du navigateur agentique sont scénarisées. Aucun modèle ne reçoit vos données. Le code ci-dessous utilise l’API de test de FrogLight pour piloter une page locale.','The agent browser demos are scripted. No model receives your data. The following code uses the FrogLight test API to drive a local page.')
    heading('page',t('Reproduire le calcul','Reproduce the calculation'))
    p("Créez un dossier `orders` avec cette page. Le champ Stock démarre à 36. Chaque modification rétablit le point d’interrogation. Cliquez sur Check pour recalculer.","Create an `orders` folder with this page. Stock starts at 36. Editing the field brings back the question mark. Click Check to recalculate.")
    code('orders/index.html')
    heading('test',t('Vérifier le résultat avant et après le clic','Check before and after the click'))
    p("Placez ce test à côté du dossier `orders`. Utilisez un kit FrogLight avec son moteur et son pont JavaScript. `page.locator` cible un élément, `click` déclenche l’action et `toHaveText` vérifie le texte affiché. La première assertion empêche un résultat figé à 12 de faire réussir le test.","Place this test next to the `orders` directory. Use a FrogLight kit with its engine and JavaScript bridge. `page.locator` targets an element, `click` triggers the action and `toHaveText` checks visible text. The initial assertion prevents a hard-coded 12 from passing the test.")
    code('orders.test.flet')
    p("Sur Mac, définissez `LILY_KIT_LIGHT` comme dans le guide d’installation. Depuis le dossier qui contient `orders`, lancez le test, compilez la page puis testez le fichier produit.","On macOS, set `LILY_KIT_LIGHT` as in the installation guide. From the directory containing `orders`, run the test, build the page and test the resulting file.")
    terminal("export FROG_ENGINE=\"$LILY_KIT_LIGHT/Engine.dylib\"\nexport FROG_JSBRIDGE=\"$LILY_KIT_LIGHT/v8/lilyframe_jsbridge.dylib\"\n\"$LILY_KIT_LIGHT/froglight\" --site orders --app --hidden --test orders.test.flet\n\"$LILY_KIT_LIGHT/froglight\" --site orders --app --size 640x400 --build orders.lfb\n\"$LILY_KIT_LIGHT/froglight\" orders.lfb --app --hidden --test orders.test.flet")
    p("Les deux exécutions doivent réussir. Remplacez `value=\"36\"` par `value=\"48\"` dans le HTML et `\"12\"` par `\"0\"` dans le test. Relancez les trois commandes pour reconstruire le fichier avant de le tester.","Both runs should pass. Replace `value=\"36\"` with `value=\"48\"` in the HTML and `\"12\"` with `\"0\"` in the test. Repeat all three commands to rebuild the file before testing it.")
    heading('review',t('Garder la décision humaine','Keep the decision human'))
    p('Pour un essai métier, séparez la lecture des données et la proposition de réponse. Présentez les quantités d’origine et le brouillon côte à côte. Si le stock évolue, refaites le contrôle avant validation. La simulation ne modifie aucun stock et n’envoie rien.','For a business trial, separate reading data from drafting a reply. Show the original quantities alongside the draft. Recheck before approval if stock changes. The simulation changes no inventory and sends nothing.')
    link(address('browser',lang)+'#pilot',t('Tester la revue avant publication','Try the release review'))
    link(address('soon',lang),t('Interrompre et reprendre la simulation','Pause and resume the simulation'))
    link(site('froglight/tests'),t('Consulter les tests FrogLight','Read the FrogLight test guide'))
  },
  scalpel() {
    intro(t('Mesurer la mémoire retenue','Measure retained memory'),t('Ouvrez puis fermez le même album plusieurs fois. Comparez la mémoire de l’application au repos avant et après ce geste.','Open and close the same album several times. Compare idle memory before and after the action.'))
    heading('pick',t('Repérer le bon processus sur macOS','Find the right process on macOS'))
    p('Depuis la racine de LilyFrame, sélectionnez dans la liste le processus principal de votre application de test. Gardez cette session de terminal ouverte pour les commandes suivantes.','From the LilyFrame root, identify the main process of your test application. Keep this terminal session open for the next commands.')
    terminal('tool=native/unbound-electron/tools/scalpel.cjs\nnode "$tool" list --filter froglight\nread -r pid')
    p('À la dernière ligne, saisissez son identifiant numérique puis validez. Le résultat de list aide à repérer la cible. La commande measure analyse son arborescence avec footprint.','On the last line enter its numeric process ID and press Return. The list output helps identify the target. The measure command uses footprint to inspect its process tree.')
    heading('compare',t('Comparer deux états','Compare two states'))
    terminal('node "$tool" measure --pid "$pid" --samples 3 --interval 1s --format json > before.json')
    p('Ouvrez l’album, fermez-le puis attendez le retour au repos. Conservez les mêmes dimensions et les mêmes images. Dans un dossier de travail vide, relevez le second état.','Open the album, close it and wait until the app is idle again. Use the same dimensions and images. In the same scratch folder, record the second state.')
    terminal('node "$tool" measure --pid "$pid" --samples 3 --interval 1s --format json > after.json\nnode "$tool" compare before.json after.json')
    fields([['measure','Prend la médiane des échantillons demandés. --picked limite le relevé aux processus désignés.','Takes the median of the requested samples. --picked restricts measurement to selected processes.'],['compare','Calcule le second relevé moins le premier. Examinez les groupes et les rôles qui contribuent à la différence.','Subtracts the first reading from the second. Inspect groups and roles contributing to the change.'],['--format json','Émet un document de schéma scalpel/1 sur la sortie standard. Vérifiez le code de sortie avant de lire les résultats.','Writes a scalpel/1 document to standard output. Check the exit code before reading results.']])
    heading('watch',t('Distinguer un cache d’une croissance continue','Distinguish caching from sustained growth'))
    terminal('node "$tool" watch --pid "$pid" --for 60s --every 5s')
    p('Répétez le geste. Une hausse qui se stabilise peut venir du cache. Si elle continue, comparez le tas JavaScript, les ressources graphiques et la mémoire native. Une hausse isolée ne suffit pas à démontrer une fuite.','Repeat the action. A rise that levels off may reflect a cache. If growth persists, compare the JavaScript heap, graphics resources and native memory. A single increase is insufficient evidence of a leak.')
    link(address('scalpel',lang),t('Voir la démonstration Scalpel','View the Scalpel demo'))
    link(site('guides/memory'),t('Établir un protocole de mesure','Design a measurement protocol'))
  },
  licence() {
    intro(t('Choisir une licence','Choose a licence'),t('Unbound et Scalpel suivent les mêmes règles que LilyFrame pour les versions qui adoptent ces conditions.','Unbound and Scalpel follow the same rules as LilyFrame for releases that adopt these terms.'))
    p('Vous pouvez utiliser l’AGPLv3 quel que soit votre chiffre d’affaires. Pour livrer une application propriétaire, Community est gratuite si le chiffre d’affaires consolidé du groupe est strictement inférieur à un million d’euros sur le dernier exercice clos. Vérifiez ce montant chaque année.','You can use AGPLv3 at any revenue level. To ship a proprietary app, Community is free if consolidated group revenue was below €1 million in the last completed financial year. Check this each year.')
    p('Enterprise permet de négocier les droits de distribution et le support. Les applications que vous ouvrez avec Unbound, leurs contenus et les composants tiers gardent leurs propres licences.','Enterprise lets you negotiate distribution rights and support. Apps opened in Unbound, their content and third-party components keep their own licences.')
    link(site('licence'), t('Comparer les trois licences et lire les textes','Compare the three licences and read the terms'))
    link(site('enterprise'), t('Demander un devis','Request a quote'))
  },
  checks() {
    intro(t('Valider un écran pilote','Validate a pilot screen'),t('Commencez par un geste que votre équipe connaît bien. Sur un écran de stock, le résultat visible après le clic est aussi important que la mémoire de la fenêtre.','Start with an action your team knows well. On an inventory screen, the visible result of a click matters as much as window memory.'))
    heading('record',t('Conserver une référence','Record a baseline'))
    p('Notez les versions, la plateforme, le moteur JavaScript, les dimensions, les polices et les données de départ. Conservez les captures et le résultat attendu dans les deux versions.','Record versions, platform, JavaScript engine, window size, fonts and initial data. Keep screenshots and the expected outcome for both versions.')
    fields([['01','Rejouez le geste au clavier, à la souris puis au toucher si disponible. Contrôlez le focus et la valeur affichée.','Replay the action with keyboard, mouse and touch where available. Check focus and the displayed value.'],['02','Redimensionnez la fenêtre et changez de langue. Testez les libellés longs et une image manquante.','Resize and change language. Test long labels and a missing image.'],['03','Mesurez démarrage à froid, cadence, plus longue interruption, mémoire au repos et après plusieurs cycles.','Measure cold launch, frame rate, longest stall, idle memory and usage after repeated cycles.'],['04','Essayez sur le matériel cible. Conservez les écarts et une manière de revenir à la version précédente.','Test on the target hardware. Record differences and keep a way to restore the previous version.']])
    heading('limits',t('Identifier les limites','Identify limitations'))
    p('Vérifiez séparément chaque module natif, dialogue système, flux réseau et vue 3D de votre application. Une animation fluide dans cette page web ne valide pas les pilotes ou les performances d’un système embarqué.','Check each native module, system dialog, network flow and 3D view in your application separately. A smooth animation on this website does not validate drivers or performance on an embedded device.')
    link(address('depth',lang),t('Explorer la scène 3D','Explore the 3D scene'))
    link(site('enterprise'),t('Choisir un scénario Entreprises','Choose an Enterprise scenario'))
  }
}
articles[chapters[index][0]]()
const next = chapters[index+1]
if(next) link(docs(next[0]),t('Suite, ','Next, ')+next[1],'next')
else link(address('begin',lang),t('Retour à Démarrer','Back to Get started'),'next')
if (location.hash) article.querySelectorAll('h2').forEach(h => {
  if (h.id === location.hash.slice(1)) h.scrollIntoView()
})
