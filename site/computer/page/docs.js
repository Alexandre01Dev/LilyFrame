import { address, bar } from './bar.js'
import { files } from './samples.js'

const lang = document.documentElement.lang
const t = (fr, en) => lang === 'fr' ? fr : en
const chapters = [
  ['start',t('Premiers pas','First steps')],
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
const p = (a,b) => make('p',article,t(a,b))
const hint = (a,b) => make('aside',article,t(a,b))
function link(url, label, cls='') {
  const a = make('a',article,label)
  a.href = url
  a.className = 'jump '+cls
}
function code(label, text=files[label]) {
  const figure = make('figure',article)
  const caption = make('figcaption',figure,label)
  const button = make('button',caption,t('Sélectionner','Select'))
  button.type = 'button'
  button.setAttribute('aria-label',t('Sélectionner le code de ','Select code for ')+label)
  const pre = make('pre',figure)
  pre.tabIndex = 0
  const source = make('code',pre,text)
  button.onclick = () => {
    pre.focus({preventScroll:true})
    const range = document.createRange()
    range.selectNodeContents(source)
    const selection = getSelection()
    selection.removeAllRanges()
    selection.addRange(range)
  }
}
function fields(rows) {
  const list = make('dl',article)
  for(const [name,fr,en] of rows){
    make('dt',list,name)
    make('dd',list,t(fr,en))
  }
}
const terminal = text => code('Terminal', text)
const articles = {
  start() {
    intro(t('Partir de votre application','Start with your app'),t('Une application Electron, un exécutable Tauri et une page web ne se lancent pas de la même façon. Commencez par identifier ce qui crée la fenêtre et ce qui dessine son contenu.','An Electron app, a Tauri binary and a web page need different starting points. Identify what creates the window and what draws its contents.'))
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
  detect() {
    intro(t('Lire le diagnostic','Read the diagnostic'),t('Pour préparer un portage en série, collectez les indices de chaque paquet et classez les cas qui demandent un essai manuel.','To plan a migration, collect the evidence for each package and identify cases that need manual testing.'))
    terminal('node native/unbound/bin/unbound-detect.js ./A.app ./B.app --json')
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
    terminal('node --test native/unbound/test/*.test.cjs')
  },
  electron() {
    intro(t('Lire le stock depuis une fenêtre','Read stock from a window'),t('Le bouton demande une quantité au processus principal. La page n’accède qu’à une fonction. Le processus garde la logique du dépôt et renvoie 36.','A button requests a quantity from the main process. The page sees one function. The process owns the warehouse logic and returns 36.'))
    p('Dans les sources de LilyFrame, créez un dossier desk à la racine. Le lanceur a besoin de Node, de FrogLight, de son moteur et du pont JavaScript. Pour tester d’abord le montage existant, ouvrez le projet fourni.','Create a desk directory at the LilyFrame source root. The launcher needs Node, FrogLight, its engine and the JavaScript bridge. To check your setup first, open the bundled project.')
    terminal('node native/unbound-electron/bin/unbound-electron.js native/unbound-electron/examples/hello')
    hint('Si le lanceur signale un pont trop ancien, utilisez le lanceur et les bibliothèques de la même distribution ou reconstruisez-les ensemble.','If the launcher reports an old bridge, use the launcher and libraries from the same distribution or rebuild them together.')
    heading('main',t('Créer la fenêtre','Create the window'))
    code('desk/package.json')
    code('desk/main.js')
    p('app.whenReady() attend le démarrage. BrowserWindow crée la fenêtre. loadFile ouvre la page du projet. ipcMain.handle associe un nom à une fonction qui vérifie la fenêtre émettrice.','app.whenReady() waits for startup. BrowserWindow creates the window. loadFile opens the local page. ipcMain.handle associates a name with a function that checks the sending window.')
    heading('bridge',t('Limiter les appels à une fonction','Expose one operation'))
    code('desk/preload.js')
    p('Le script de préchargement expose depot.stock. ipcRenderer.invoke renvoie une promesse. Gardez cette interface étroite et réservez l’exemple aux fichiers locaux de confiance.','The preload exposes depot.stock. ipcRenderer.invoke returns a promise. Keep this interface narrow and use this example only with trusted local files.')
    code('desk/index.html')
    heading('run',t('Vérifier la réponse','Check the response'))
    terminal('node native/unbound-electron/bin/unbound-electron.js ./desk')
    p('Cliquez sur Stock. Le point d’interrogation doit devenir 36. Si la page reste vide, vérifiez le chemin de loadFile et du script de préchargement. Si le clic échoue, comparez le nom du canal dans les deux processus.','Click Stock. The question mark should change to 36. If the page stays blank, check the loadFile and preload paths. If the click fails, compare channel names in both processes.')
    fields([['UNBOUND_ELECTRON_FROGLIGHT','Chemin de l’exécutable FrogLight.','Path to the FrogLight executable.'],['FROG_ENGINE','Bibliothèque du moteur.','Engine library.'],['FROG_JSBRIDGE','Bibliothèque du pont JavaScript compatible avec ce moteur.','JavaScript bridge library compatible with this engine.']])
    link(address('script',lang),t('Explorer la démonstration JavaScript','Explore the JavaScript demo'))
  },
  hosts() {
    intro(t('Choisir un chemin de portage','Choose a porting path'),t('Le point d’intégration dépend de ce qui ouvre la fenêtre. Distinguez l’adaptateur présent dans les sources, les options du lanceur et la compatibilité de votre logiciel.','The integration point depends on what opens the window. Check the source adapter, launcher support and application compatibility separately.'))
    heading('tauri',t('Tauri avec les sources','Tauri from source'))
    p('Une application Tauri conserve son moteur à la compilation. Le détecteur peut indiquer ready pour le module unbound-tauri, puis le lancement du binaire existant s’arrête avec le code 2. Reconstruisez depuis les sources avec tauri-runtime-froglight.','A Tauri app keeps its build-time runtime. The detector can mark unbound-tauri ready while launching the existing binary still stops with code 2. Rebuild from source with tauri-runtime-froglight.')
    p('Dans native/unbound-tauri, examinez les dépendances et la version de Tauri du projet. Désactivez les fonctionnalités par défaut de tauri et choisissez ce constructeur avant d’ajouter vos commandes.','In native/unbound-tauri, check dependencies against your Tauri version. Disable tauri default features and select this builder before registering your commands.')
    code('Rust', 'let builder = tauri::Builder::<\n    tauri_runtime_froglight::FrogRuntime<tauri::EventLoopMessage>\n>::new();')
    heading('launcher',t('Quand le programme ouvre Chrome','When the application opens Chrome'))
    p('Un lanceur qui accepte un chemin configurable vers Chrome peut passer une adresse à unbound-chromium. Le mode application et les dimensions initiales ont une traduction. Le protocole DevTools reste hors de ce périmètre et une demande incompatible peut renvoyer le code 3.','A launcher that accepts a configurable Chrome path can pass a URL to unbound-chromium. App mode and initial window size have equivalents. The DevTools protocol is outside this scope and an unsupported request can return code 3.')
    terminal('node native/unbound/bin/unbound-chromium.js --app=https://example.com --window-size=960,680')
    heading('limits',t('Vérifier les autres cas','Check other cases'))
    fields([['WebView2, CEF','Le lanceur général repère ces moteurs. Les modules webview2-shim et cef-shim y restent marqués indisponibles.','The general launcher recognises these engines. It marks webview2-shim and cef-shim unavailable.'],['NW.js','Le partage de Node et du document dans la même page limite le portage. Le module est annoncé indisponible.','Sharing Node and the document in one page limits migration. The adapter is marked unavailable.'],['Qt WebEngine, Chromium','Le détecteur ne propose pas de remplacement direct du moteur d’un navigateur complet ou de Qt WebEngine.','Detection offers no direct engine replacement for a complete browser or Qt WebEngine.']])
    link(site('reference/native'),t('Intégrer LilyFrame dans une fenêtre existante','Embed LilyFrame in an existing window'))
  },
  browser() {
    intro(t('Ouvrir une page, puis la garder','Open a page, then keep it'),t('Unbound Browser charge la page en direct. Unbound Web crée une application locale à partir d’une page publique et des ressources qu’il peut conserver.','Unbound Browser loads a live page. Unbound Web builds a local app from a public page and the assets it can save.'))
    heading('browser',t('Naviguer en direct','Browse live'))
    p('Avec les commandes Unbound installées sur un Mac Apple Silicon, ouvrez d’abord la page sans ses scripts. Le navigateur natif utilise V8 par défaut. Le mode privé sépare la session du profil habituel.','With the Unbound commands installed on an Apple silicon Mac, start by viewing the page without its scripts. The native browser defaults to V8. Private mode separates the session from the regular profile.')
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
    intro(t('Contrôler une commande','Check an order'),t('Une ligne de commande demande 48 capteurs. Le dépôt en a 36. Un test reproductible vérifie l’écart de 12. Une personne décide ensuite quelle réponse proposer au client.','An order calls for 48 sensors. The warehouse holds 36. A repeatable test checks the shortfall of 12. A person then decides what to offer the customer.'))
    link('../../invisible/?lang='+lang,t('Voir le navigateur invisible','See the invisible browser'))
    hint('Les démonstrations du navigateur agentique sont scénarisées. Aucun modèle ne reçoit vos données. Le code ci-dessous utilise l’API de test de FrogLight pour piloter une page locale.','The agent browser demos are scripted. No model receives your data. The following code uses the FrogLight test API to drive a local page.')
    heading('page',t('Reproduire le calcul','Reproduce the calculation'))
    p('Créez un dossier orders avec cette page. Les deux valeurs sont visibles dans le document. Le bouton recalcule la quantité manquante à partir de ces valeurs.','Create an orders folder containing this page. Both quantities appear in the document. The button recalculates the shortfall using those quantities.')
    code('orders/index.html')
    heading('test',t('Vérifier le résultat avant et après le clic','Check before and after the click'))
    p('Placez ce test à côté du dossier orders. page.locator cible un élément. click déclenche l’action et toHaveText vérifie le texte affiché. La première assertion empêche un résultat figé à 12 de faire réussir le test.','Place this test next to the orders directory. page.locator targets an element. click triggers the action and toHaveText checks visible text. The initial assertion prevents a hard-coded 12 from passing the test.')
    code('orders.test.flet')
    terminal('froglight --site orders --app --hidden --test orders.test.flet\nfroglight --site orders --app --size 640x400 --build orders.lfb\nfroglight orders.lfb --app --hidden --test orders.test.flet')
    p('Les deux exécutions doivent réussir. Remplacez 36 par 48 dans le HTML et attendez 0 dans le test. Reconstruisez le fichier compilé avant de relancer le dernier contrôle.','Both runs should pass. Change 36 to 48 in the HTML and expect 0 in the test. Rebuild the compiled file before rerunning the last check.')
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
