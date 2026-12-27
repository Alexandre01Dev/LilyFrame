// Self-contained product sketches. No accounts, external requests or model calls.
const lab = document.querySelector('[data-lab]')
const lang = document.documentElement.lang, fr = lang === 'fr'
const t = (a,b) => fr ? a : b
const items = [
  [t('Automobile','Automotive'), t('Un habitacle à votre mesure','A cabin that feels like yours'), t('Réglez la température côté conducteur. Le cadran et la lumière de l’habitacle suivent votre geste.', 'Adjust the driver’s temperature. The dial and cabin lighting follow the control.'), 'rendering', t('Découvrir le rendu 3D','Explore 3D rendering')],
  [t('Navigateur IA','AI browser'), t('Laissez l’agent vérifier la commande','Let the agent check an order'), t('Bientôt. Ici, un exemple sans IA. Faites varier le stock du dépôt. Vérifiez la quantité manquante puis relisez le message proposé au client.', 'Coming soon. This example runs without AI. Adjust the warehouse stock. Check the shortfall, then review the proposed reply to the customer.'), 'coming-soon', t('Voir le prototype Unbound','Explore the Unbound prototype')],
  [t('Embarqué','Embedded'), t('Une interface, trois formats','One interface, three displays'),t('Passez d’un grand panneau à un écran de poche. La courbe et la commande restent accessibles, même sur une surface étroite.','Switch from a wide panel to a handheld screen. The chart and control stay within reach on the narrow screen.'),'', t('Intégrer le moteur natif','Embed the native engine')],
  [t('Logiciels','Software'),t('Repérez la mémoire retenue','See what stays in memory'),t('Ouvrez puis fermez un album de travail. Comparez la mémoire conservée avec et sans libération des images.', 'Open and close a project album. Compare memory use when images are retained or released.'),'scalpel', t('Essayer Scalpel','Try Scalpel')]
]
// `data-base`: the folder of the whole site, seen from the page that holds this one. Without the documentation, no link goes there.
const base = lab.dataset.base ?? '../../', docs = !lab.dataset.base
const local = k => base+'computer/page/'+k+'.html?lang='+lang
lab.innerHTML = `<div class="cases" role="group" aria-label="${t('Secteur','Sector')}">${items.map(([name],i)=>`<button type="button" data-case="${i}" aria-pressed="false">${name}</button>`).join('')}</div>
<div class="showroom"><div class="description"><small></small><strong></strong><p></p><a></a></div><div class="display"></div></div>`
const display = lab.querySelector('.display'), about = lab.querySelector('.description')
const $ = s=>display.querySelector(s)
const demo = t('Données simulées','Simulated data')
const button=(id,label)=>`<button type="button" data-act="${id}">${label}</button>`
const views = [
  () => {
    const ticks = Array.from({length:51},(_,i)=>`<path transform="rotate(${-125+5*i} 160 148)" d="M160 12v${i%5===0?11:5}" stroke="${i%5===0?'#d9f7fe':'#7aa8b6'}" stroke-width="2"/>`).join('')
    display.innerHTML=`<div class="dash"><svg viewBox="0 0 320 258" aria-hidden="true">${ticks}
    <path d="M63.34 215.68 A118 118 0 1 1 256.66 215.68" stroke="#264953" fill="none" stroke-width="6" stroke-linecap="round"/>
    <path class="arc" pathLength="100" d="M63.34 215.68 A118 118 0 1 1 256.66 215.68" fill="none" stroke-width="7" stroke-linecap="round"/>
    <g fill="none" stroke="currentColor" stroke-width="3.5" stroke-linecap="round"><path d="M138 81h32a6 6 0 1 0-5-9M145 90h33M149 99h10a6 6 0 1 1-5 9"/></g>
    <text x="160" y="185" text-anchor="middle" fill="#f3fcff" font-size="68"></text>
    <text x="160" y="216" text-anchor="middle" fill="#bad5df" font-size="14" letter-spacing="3">AUTO</text></svg>
    <label>${t('Température conducteur','Driver temperature')}<input type="range" min="16" max="28" value="21.5" step=".5"></label></div>`
    const input=$('input')
    input.oninput=()=>{
      const v=Number(input.value), percent=(v-16)/12
      const color=v<20?'#61dbff':v<23?'#77f1c2':v<25?'#ffd687':'#ff9679'
      $('.dash').style.setProperty('--air',color)
      $('text').textContent=v.toLocaleString(lang,{minimumFractionDigits:1})+'°'
      input.setAttribute('aria-valuetext',$('text').textContent+' C')
      $('.arc').setAttribute('stroke-dasharray',100*percent+' 100')
    }
    input.oninput()
  },
  () => {
    // The scenario reads this document or the fixtures below. No remote inference or outbound action.
    const paths=[
      [t('Commande','Order'),items[1][1],items[1][2],t('Vérifier le stock','Check stock'),t('Préparer la réponse','Draft reply')],
      [t('Page web','Web page'),t('Contrôlez une page avant livraison','Check a page before shipping'),t('Le prototype examine cette page ouverte dans votre navigateur. Il relève la langue, les titres et les images sans attribut alt, puis prépare une note de vérification.','The prototype inspects this very page in your browser. It reads the language, headings and images without an alt attribute, then prepares a review note.'),t('Examiner la page','Inspect page'),t('Préparer la note','Draft note')],
      [t('Assistance','Support'),t('Orientez une demande client','Route a customer request'),t('Choisissez une demande. L’assistant suggère une équipe et rédige une première réponse. Votre équipe peut la modifier avant de décider.','Choose a ticket. The assistant suggests a team and drafts a first reply. Your team can edit it before deciding.'),t('Trier la demande','Triage ticket'),t('Préparer la réponse','Draft reply')]
    ]
    const tickets=[
      [t('L’écran se fige après plusieurs ouvertures de l’album.','The screen freezes after opening the album several times.'),t('Performance','Performance'),t('Quelle taille fait l’album et combien de fois l’avez-vous ouvert avant le blocage ?','How large is the album, and how many times did you open it before it froze?')],
      [t('Le libellé français est coupé sur le petit écran.','The French label is clipped on the small display.'),t('Interface','Interface'),t('Quelle est la définition de l’écran et quel libellé est tronqué ?','What is the display resolution, and which label is cut off?')]
    ]
    display.innerHTML=`<div class="agent"><div class="workflows" role="group" aria-label="${t('Parcours','Workflow')}">${paths.map(([name],i)=>button('path-'+i,name)).join('')}</div>
      <div class="task"></div><p role="status"></p><textarea hidden rows="4" maxlength="500" aria-label="${t('Brouillon local','Local draft')}" spellcheck="false"></textarea>
      <div class="actions">${button('step','')}${button('cancel',t('Annuler','Cancel'))}</div></div>`
    const draft=$('textarea'), step=$('[data-act=step]'), cancel=$('[data-act=cancel]'), task=$('.task')
    let at=0, type=0, ticket=0, result
    const nav=[...display.querySelectorAll('.workflows button')]
    function select(i){
      type=i
      const [,title,copy]=paths[i]
      about.querySelector('strong').textContent=title
      about.querySelector('p').textContent=copy
      const code=about.querySelector('.code-link')
      code.textContent=(i===0?t('Reproduire le contrôle en code','Reproduce the check in code'):t('Consulter le guide d’automatisation','Read the automation guide'))
      nav.forEach((b,j)=>b.setAttribute('aria-pressed',String(i===j)))
      if(i===0){
        task.innerHTML=`<div class="url">${t('Achats','Orders')} / 018</div><div class="order"><div>${t('Demande','Requested')}<b>48</b></div><div>${t('En stock','In stock')}<b></b></div><div>${t('Écart','Gap')}<b></b></div></div>
          <label class="supply">${t('Stock du dépôt','Warehouse stock')}<input type="range" min="0" max="48" step="1" value="36"></label>`
        $('input').oninput=()=>change(0)
      } else if(i===1){
        task.innerHTML=`<div class="url">enterprise.html</div><div class="order"><div>Lang<b></b></div><div>H1<b></b></div><div>H2<b></b></div></div>`
      } else {
        task.innerHTML=`<div class="url">Support</div><div class="request"></div>${button('other',t('Autre demande','Switch ticket'))}`
        $('[data-act=other]').onclick=()=>{ticket=1-ticket;change(0)}
      }
      change(0)
    }
    function check(){
      const numbers=display.querySelectorAll('.order b')
      if(type===1){
        const language=document.documentElement.lang
        const title=document.querySelector('main h1')?.textContent.trim() || document.title
        const h1=document.querySelectorAll('h1').length, h2=document.querySelectorAll('h2').length
        const missing=document.querySelectorAll('img:not([alt])').length
        const facts=[language,h1,h2]
        numbers.forEach((e,i)=>e.textContent=at===0?'–':facts[i])
        return [
          t('Lisez la structure du document affiché.','Read the structure of the current document.'),
          t(`Images sans attribut alt : ${missing}.`,`Images missing an alt attribute: ${missing}.`),
          t(`« ${title} » (${language}) : ${h1} H1, ${h2} H2. Images sans alt : ${missing}. À vérifier à la main : pertinence des descriptions et ordre de lecture.`,`“${title}” (${language}) : ${h1} H1, ${h2} H2. Images missing alt: ${missing}. Manually check descriptions and reading order.`)
        ]
      }
      if(type===2){
        const [request,team,reply]=tickets[ticket]
        $('.request').textContent=request
        return [t('Demande à classer.','Unassigned ticket.'),t('Équipe suggérée : ','Suggested team: ')+team,t('Bonjour, merci pour votre signalement. ','Hello, thank you for the report. ')+reply]
      }
      const [order,available,gap]=numbers
      const supply=$('input')
      const wanted=Number(order.textContent), stock=Number(supply.value), missing=Math.max(0,wanted-stock)
      available.textContent=String(stock)
      gap.textContent=missing?'−'+missing:'0'
      const offer=missing===0?t('Bonjour, les 48 capteurs sont disponibles. Souhaitez-vous une livraison en une fois ?','Hello, all 48 sensors are available. Would you like a single shipment?')
        : stock===0?t('Bonjour, les 48 capteurs sont en attente de réapprovisionnement. Souhaitez-vous être prévenu dès leur retour ?','Hello, all 48 sensors are out of stock. Shall we notify you when they return?')
        : t(`Bonjour, nous pouvons livrer ${stock} sur 48 dès maintenant. Souhaitez-vous recevoir le solde de ${missing} au prochain réapprovisionnement ?`,`Hello, we can ship ${stock} of 48 now. Would you like the remaining ${missing} when stock is replenished?`)
      return [t('Commande 018, 48 capteurs demandés.','Order 018, 48 sensors requested.'),t(stock+' en stock. '+missing+' à compléter.',stock+' in stock. '+missing+' outstanding.'),offer]
    }
    function change(next){
      at=next
      $('.agent').dataset.at=at
      if(at<=1)result=check()
      if(type===0)$('input').disabled=at>=2
      if(type===2)$('[data-act=other]').hidden=at>=2
      draft.hidden=at!==2
      draft.value=at===2?result[2]:''
      for(const b of nav)b.disabled=at===2
      $('[role=status]').textContent=[result[0],result[1],t('Relisez et ajustez la proposition.','Review and edit the proposal.'),t('Décision validée dans la démo. Aucun message envoyé.','Approved in this demo. No message sent.')][at]
      step.disabled=false
      step.textContent=[paths[type][3],paths[type][4],t('Valider la simulation','Confirm simulation'),t('Recommencer','Restart')][at]
      cancel.hidden=at===0||at===3
    }
    nav.forEach((b,i)=>b.onclick=()=>{
      select(i)
      history.replaceState(history.state,'','#'+agentCases[i])
    })
    draft.oninput=()=>{step.disabled=!draft.value.trim()}
    step.onclick=()=>change((at+1)%4)
    cancel.onclick=()=>{change(0);step.focus()}
    select(Math.max(0,agentCases.indexOf(location.hash.slice(1))))
  },
  () => {
    display.innerHTML=`<div class="device"><div class="monitor"><span>${t('Capteur','Sensor')} A7</span><strong>48 %</strong>
    <svg viewBox="0 0 300 82" aria-hidden="true"><path fill="#64dbb622" stroke="none" d="M0 64L26 56 48 58 76 24 106 40 122 22 149 45 188 52 222 26 256 38 300 10V82H0Z"/><path fill="none" stroke="#7cf2c3" stroke-width="3" d="M0 64L26 56 48 58 76 24 106 40 122 22 149 45 188 52 222 26 256 38 300 10"/></svg>
    ${button('details',t('Détails','Details'))}<span hidden role="status">${t('Humidité : de 36 à 48 %','Humidity: 36 to 48%')}</span></div>
    <div class="actions">${[0,1,2].map((n)=>button(n,[t('Panneau','Panel'),t('Tablette','Tablet'),t('Poche','Handheld')][n])).join('')}</div></div>`
    const controls=[...display.querySelectorAll('.actions button')]
    for (const [i,b] of controls.entries()) b.onclick=()=>{
      $('.monitor').dataset.size=['panel','tablet','pocket'][i]
      controls.forEach(k=>k.setAttribute('aria-pressed',String(k===b)))
    }
    controls[0].click()
    $('[data-act=details]').onclick=e=>{const out=$('[role=status]');out.hidden=!out.hidden;e.currentTarget.setAttribute('aria-expanded',String(!out.hidden))}
  },
  () => {
    const names=[t('Application','App'),t('Images','Images')]
    display.innerHTML=`<div class="memory-demo"><small>${t('Album de travail','Project album')}</small><output></output>
      <div class="usage"><i></i><i></i></div><div class="legend"><span>${names[0]} : 103</span><span>${names[1]}</span></div>
      <div class="actions">${button('album','')}${button('free',t('Libérer les images','Release images'))}</div></div>`
    let open=false, images=0
    function update(){
      $('output').textContent=(103+images)+(fr?' Mo':' MB')
      $('.usage i+i').style.width=(images/2)+'%'
      $('.legend span+span').textContent=names[1]+' : '+images
      $('[data-act=album]').textContent=open?t('Fermer l’album','Close album'):t('Ouvrir l’album','Open album')
      $('[data-act=free]').disabled=open||!images
    }
    $('[data-act=album]').onclick=()=>{open=!open;images=open?74:24;update()}
    $('[data-act=free]').onclick=()=>{images=0;update()}
    update()
  }
]
function show(index) {
  const [name,title,copy,page,label]=items[index]
  for(const b of lab.querySelectorAll('[data-case]'))b.setAttribute('aria-pressed',String(+b.dataset.case===index))
  about.querySelector('small').textContent=index===1?t('Simulation, aucun modèle appelé','Simulation, no model is called'):demo
  about.querySelector('strong').textContent=title
  about.querySelector('p').textContent=copy
  const link=about.querySelector('a')
  link.textContent=label
  link.hidden=!page&&!docs
  link.href=page?local(page):'reference/native.html'
  about.querySelector('.code-link')?.remove()
  if(index===1){
    const code=document.createElement('a')
    code.className='code-link'
    code.href=local('docs')+'&topic=automation'
    code.textContent=t('Reproduire le contrôle en code','Reproduce the check in code')
    about.append(code)
  }
  views[index]()
}
for(const b of lab.querySelectorAll('[data-case]'))b.onclick=()=>{
  const i=+b.dataset.case
  if(b.getAttribute('aria-pressed')==='true')return
  history.replaceState(history.state,'','#'+cases[i])
  show(i)
}
const cases=['automotive','agent','embedded','software']
const agentCases=['agent','agent-web','agent-support']
function selectCase(){
  const slug=location.hash.slice(1), workflow=agentCases.indexOf(slug)
  const index=workflow>=0?1:cases.indexOf(slug)
  show(Math.max(0,index))
  if(index>=0){
    // On small screens leave enough room for both the scenario name and the first controls.
    requestAnimationFrame(()=>lab.scrollIntoView({block:'start',behavior:'instant'}))
  }
}
selectCase()
addEventListener('hashchange',selectCase)
