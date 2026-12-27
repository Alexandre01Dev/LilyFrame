import assert from 'node:assert/strict'
import {Play} from '../sections/game/pc/trial-all/play.js'
import {strings} from '../sections/game/pc/trial-all/strings.js'
import {build} from '../sections/game/pc/trial-all/world.js'
const gen=build()
let step
do step=gen.next(); while(!step.done)
for(const lang of ['fr','en']){
 const p=new Play(step.value,{set(){},call(){}},strings[lang].game)
 for(let i=0;i<9100&&!p.over;i++)p.step(1/60)
 console.log(lang,p.clock,p.lit,p.over)
 assert.equal(p.over?.won,true)
 p.alone=false;p.begin()
 for(let i=0;i<9100&&!p.over;i++)p.step(1/60)
 assert.equal(p.over?.won,false)
 p.begin();assert.equal(p.lit.length,0);assert.equal(p.clock,0)
}
