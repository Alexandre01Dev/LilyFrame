// A local release-review exercise. The check reads the current example page, never a remote system.
import {address} from './bar.js'
const lang=document.documentElement.lang
const t=(fr,en)=>lang==='fr'?fr:en
const root=document.querySelector('#pilot')
const site='../../site/'+lang+'/enterprise.html#agent'
const guide=address('docs',lang)+'&topic=automation'
const names=[t('Connexion','Sign-in'),t('Recherche','Search'),t('Panier','Cart')]
const ready=t('Réussi','Passed'),failed=t('Échec','Failed')
const region=t('Boutique · Tests avant publication','Store · Release checks')
const approve=t('Valider la note','Approve note')
root.innerHTML=`
  <div class="pilot-intro">
    <small>${t('Navigateur agentique · Prototype','Agentic browser · Prototype')}</small>
    <h2>${t('L’agent vérifie.<br>Vous décidez.','The agent checks.<br>You decide.')}</h2>
    <p>${t('Votre équipe s’apprête à livrer une nouvelle version. L’agent lit les résultats affichés, repère les échecs et prépare une note pour l’équipe. Modifiez un résultat en cours de route pour voir comment il réagit.','Your team is about to ship a new release. The agent reads the results on the page, finds failures and drafts a note for the team. Change a result along the way to see how it responds.')}</p>
    <p class="pilot-disclaimer">${t('Simulation locale sur données fictives. Des règles jouent le rôle de l’IA. Aucun envoi ni déploiement.','Local simulation with sample data. Rules stand in for AI. Nothing is sent or deployed.')}</p>
    <a class="pilot-guide" href="${guide}">${t('Lire le code d’un contrôle automatisé','See the code behind an automated check')} →</a>
  </div>
  <div class="pilot-pane">
    <div class="pilot-tab"><i aria-hidden="true"></i> Unbound Browser <span>${t('Démo','Demo')}</span></div>
    <div class="pilot-app">
      <strong>${region}</strong>
      <div class="pilot-checks">${names.map((name,i)=>`<label class="pilot-row"><span>${name}</span><select><option value="pass">${ready}</option><option value="fail" ${i===2?'selected':''}>${failed}</option></select></label>`).join('')}</div>
    </div>
    <div class="pilot-assistant">
      <small>${t('Assistant · Simulation','Assistant · Simulation')}</small>
      <p role="status"></p>
      <label class="pilot-note" hidden>${t('Note modifiable','Editable note')}<textarea maxlength="500" rows="3" spellcheck="false"></textarea></label>
      <div class="pilot-actions">
        <button type="button" class="night-first"></button>
        <button type="button" class="night-other" hidden>${t('Annuler','Cancel')}</button>
      </div>
    </div>
  </div>
  <div class="pilot-more">
    <h3>${t('Trois autres gestes à déléguer','Three more tasks to delegate')}</h3>
    ${[['',t('Comparer une commande au stock','Compare an order with stock')],['-web',t('Vérifier une page web','Review a web page')],['-support',t('Trier les demandes clients','Triage support tickets')]].map(([suffix,label])=>`<a href="${site+suffix}">${label} <span>↗</span></a>`).join('')}
  </div>`
const find=selector=>root.querySelector(selector)
const message=find('[role=status]'), action=find('.night-first'), cancel=find('.night-other')
const inputs=[...root.querySelectorAll('select')]
const draft=find('textarea'), note=find('.pilot-note')
let phase='idle', snapshot='', timer
function read(){
  return inputs.map(input=>({name:input.previousElementSibling.textContent,status:input.value}))
}
function reset(reason=t('Prêt à examiner les trois contrôles.','Ready to review three checks.')){
  clearTimeout(timer)
  phase='idle'
  root.dataset.phase=phase
  snapshot=''
  message.textContent=reason
  draft.value=''
  cancel.hidden=note.hidden=true
  action.disabled=false
  action.textContent=t('Examiner la page','Review page')
  for(const input of inputs){
    input.dataset.result=input.value
    input.closest('label').classList.remove('inspecting','reviewed')
  }
}
function changed(){
  if(phase==='reading'||phase==='draft')reset(t('Les résultats ont changé. Relancez la lecture pour mettre la note à jour.','Results changed. Run the review again to update the note.'))
  else reset()
}
function run(){
  const data=read()
  snapshot=JSON.stringify(data)
  phase='reading'
  root.dataset.phase=phase
  action.disabled=true
  cancel.hidden=false
  action.textContent=t('Lecture…','Reading…')
  const reduced=matchMedia('(prefers-reduced-motion: reduce)').matches
  let i=0
  function visit(){
    if(snapshot!==JSON.stringify(read()))return changed()
    if(i>0){
      const previous=inputs[i-1].closest('label')
      previous.classList.remove('inspecting')
      previous.classList.add('reviewed')
    }
    if(i<inputs.length){
      inputs[i].closest('label').classList.add('inspecting')
      message.textContent=t('Lecture','Reading')+' '+(i+1)+' / '+data.length+' · '+data[i].name
      i++
      timer=setTimeout(visit,reduced?0:430)
      return
    }
    const issues=data.filter(item=>item.status==='fail').map(item=>item.name)
    const summary=(data.length-issues.length)+' / '+data.length+t(' au vert.',' passed.')
    message.textContent=summary+' '+t('Relisez la note.','Review the note.')
    draft.value=issues.length
      ? t('Les tests suivants ont échoué sur la boutique. Merci de vérifier puis de relancer ','The following store tests failed. Please investigate and rerun ')+issues.map(name=>t('« '+name+' »','“'+name+'”')).join(', ')+t(' avant publication.',' before release.')
      : t('Les trois contrôles passent. La version est prête pour la revue de l’équipe.','All three checks pass. This release is ready for team review.')
    phase='draft'
    root.dataset.phase=phase
    action.textContent=approve
    action.disabled=false
    note.hidden=false
  }
  visit()
}
action.onclick=()=>{
  if(phase==='idle')return run()
  if(phase==='done')return reset()
  if(phase!=='draft'||!draft.value.trim())return
  if(snapshot!==JSON.stringify(read()))return changed()
  phase='done'
  root.dataset.phase=phase
  message.textContent=t('Note validée dans la simulation. Aucun message envoyé.','Approved in this simulation. No message sent.')
  draft.value=''
  note.hidden=cancel.hidden=true
  action.textContent=t('Recommencer','Restart')
}
cancel.onclick=()=>{reset(t('Vérification annulée.','Review cancelled.'));action.focus()}
draft.oninput=()=>{action.disabled=!draft.value.trim()}
for(const input of inputs)input.onchange=changed
reset()
// Only the dedicated Navigator page loads this module and stylesheet.
async function connect(){
  const hero=document.querySelector('#browser')
  if(hero.getAttribute('aria-busy')==='true')await new Promise(resolve=>{
    const observer=new MutationObserver(()=>{if(!hero.hasAttribute('aria-busy')){observer.disconnect();resolve()}})
    observer.observe(hero,{attributes:true,attributeFilter:['aria-busy']})
  })
  const back=hero.querySelector('.far-words button')
  if(back){
    hero.querySelector('.far-first').textContent=t(
      'LilyFrame dessine les pages et V8 exécute leur JavaScript dans une fenêtre écrite en Froglet. Essayez notre prototype de navigateur agentique sur une boutique de démonstration. Il repère les tests en échec et prépare un bilan pour votre équipe.',
      'LilyFrame draws pages and V8 runs their JavaScript in a window written in Froglet. Try our agentic browser prototype on a sample store. It spots failed tests and drafts a report for your team.'
    )
    const link=document.createElement('a')
    link.className='night-first pilot-start'
    link.href='#pilot'
    link.textContent=t('Essayer le prototype d’agent IA','Try the AI agent prototype')
    back.before(link)
    const guide=document.createElement('a')
    guide.href=address('soon',lang)
    guide.textContent=t('Piloter un formulaire pas à pas','Drive a form step by step')+' →'
    guide.className='pilot-guide'
    find('.pilot-intro').append(guide)
  }
  if(location.hash==='#pilot'){
    const events=new AbortController()
    const align=()=>{
      if(!events.signal.aborted&&location.hash==='#pilot')root.scrollIntoView({block:'start',behavior:'instant'})
    }
    const size=new ResizeObserver(align)
    function stop(){events.abort();size.disconnect()}
    for(const type of ['pointerdown','wheel','touchstart','keydown','hashchange'])
      addEventListener(type,stop,{once:true,passive:true,capture:true,signal:events.signal})
    size.observe(hero)
    setTimeout(stop,2500)
    await document.fonts.ready
    align()
  }
}
connect()
