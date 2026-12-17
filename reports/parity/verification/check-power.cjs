// Exercises fixed local charts without a browser, clipboard, network or external devices.
'use strict';
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const assert = require('node:assert/strict');
const read = f=>fs.readFileSync(path.resolve(__dirname,f),'utf8').replace(/\r\n/g,'\n');
const html=read('../../../output/Pilot-Power.html');
const records=f=>{
 const [head,...data]=read(f).trim().split('\n');
 const names=head.split(',');
 return data.map(x=>{
  const fields=x.split(',');assert.equal(names.length,fields.length);
  return Object.fromEntries(names.map((k,i)=>[k,fields[i]]));
 });
};
const fields={};
for(const [,id] of html.matchAll(/ id="([\w-]+)"/g)){
 assert.ok(!fields[id]);
 fields[id]={attrs:{},events:{},setAttribute(k,v){this.attrs[k]=v;},addEventListener(k,f){this.events[k]=f;}};
}
function get(id){assert.ok(fields[id],id);return fields[id];}
for(const [,id,src] of html.matchAll(/<select id="(\w+)">([\s\S]*?)<\/select>/g)){
 const list=[...src.matchAll(/<option value="([^"]+)"( selected)?>/g)];
 const x=get(id);
 x.allowed=list.map(m=>m[1]);x.value=(list.find(m=>m[2])||list[0])[1];
}
get('values').textContent=html.split('id="values">')[1].split('</script>')[0];
const content=JSON.parse(get('values').textContent);
vm.runInNewContext(html.split('<script>')[1].split('</script>')[0],{document:{getElementById:get}},{timeout:3000});
const set=(key,value)=>{assert.ok(get(key).allowed.includes(value));get(key).value=value;get(key).events.change();};
const view=id=>get(id).innerHTML;
const waveform=(key,n)=>{
 const svg=view(key);assert.doesNotMatch(svg,/undefined|NaN|Infinity/);
 assert.ok(get(key).attrs['aria-label']);
 const shapes=[...svg.matchAll(/points="([^"]+)"/g)].map(x=>x[1].split(' '));
 assert.deepEqual(shapes.map(s=>s.length),[2*n,n]);
 for (const pair of shapes.flat()){
  const [x,y]=pair.split(',').map(Number);
  assert.ok(x>=64&&x<=650&&y>=30&&y<=244,JSON.stringify({key,x,y}));
 }
};
function contains(id,txt){assert.ok(view(id).includes(txt),id+' expected '+txt);}
const cold=records('regulator/cold.csv');
const settle=records('regulator/settles.csv');
assert.equal(get('coldCase').value,'coldB');
get('compare').events.click();assert.equal(get('coldCase').value,'coldA');
get('compare').events.click();assert.equal(get('coldCase').value,'coldB');
for(const item of cold){
 const q=settle.find(t=>t.id===item.id);
 set('coldCase',item.id);
 for(const scale of get('scale').allowed){
  set('scale',scale);
  waveform('bootPlot',scale==='zoom'?60:1020);
  contains('coldRead',Number(item.at_5100us_V).toFixed(3));
  if(item.id==='coldA'){contains('coldRead','Undetermined');}
  else{contains('coldRead','Dropped back '+q.intervals+' times');contains('coldRead',Number(q.longest_dip_us).toFixed(2));}
 }
}
let count=0;const cases=records('regulator/cases.csv');const budgets=records('regulator/cross.csv');
for(const c of cases){
 set('amps',c.hi_A);set('cap',c.output_uF);set('esr',c.output_ESR_mohm);
 let reference=view('loadPlot');waveform('loadPlot',360);
 assert.ok(get('loadHint').textContent.startsWith(c.id+' · '));
 for(const board of get('board').allowed){
  set('board',board);
  for(const r of get('res').allowed){
   set('res',r);
   const match=budgets.filter(q=>q.id===c.id&&q.board===board&&q.contact_mohm===r);
   assert.equal(match.length,2);count+=2;
   assert.ok(view('loadPlot')===reference);
   for(const row of match)contains('loadRead',Number(row.new_final_less_excursion_mV).toFixed(2));
   assert.equal((view('resRows').match(/<tr /g)||[]).length,6);
   assert.equal((view('resRows').match(/class="selected"/g)||[]).length,1);
   contains('resRows','● '+r+' mΩ');
   assert.doesNotMatch(view('loadRead'),/undefined|NaN/);
  }
 }
}
assert.equal(count,432);get('stress').events.click();
const worst=budgets.reduce((v,w)=>Number(v.new_final_less_excursion_mV)<Number(w.new_final_less_excursion_mV)?v:w);
assert.equal(worst.board,get('board').value);assert.equal(worst.contact_mohm,get('res').value);
contains('loadRead',Number(worst.new_final_less_excursion_mV).toFixed(2));
const host=records('contacts/host.csv');
for(const k of get('pinBoard').allowed)for(const r of get('pinR').allowed){
 set('pinBoard',k);set('pinR',r);
 const z=host.filter(x=>x.board===k&&x.load_mA==='1150'&&x.R83===r&&[77,79,81,85,87].every(p=>x['R'+p]==='20'));
 assert.equal(z.length,1);
 for(const pin of [77,79,81,83,85,87])contains('pinPlot',Number(z[0]['I'+pin+'_mA']).toFixed(1));
 contains('pinRead','contact '+z[0].peak_pin+' carries the most current');
}
let bands=0;
const all={...content.cold,...Object.fromEntries(Object.values(content.loads).map(o=>[o.id,o]))};
for(const r of records('regulator/bands.csv')){
 if(!all[r.id])continue;
 const i=r.region==='step'?Number(r.begin_us)-140:Number(r.begin_us)/5;
 assert.deepEqual(all[r.id].wave[i],['low_V','high_V','time_weighted_mean_V'].map(k=>Math.round(Number(r[k])*1e6)||0));
 bands++;
}
assert.equal(bands,14640);
console.log('PASS 8 startup cases x 2 chart scales, 18 load waveforms, 432 budget rows, 4 contact choices, 14640 displayed bands and both comparison buttons.');
console.log('Static data and JS using DOM test doubles. No visual browser, device or external service test.');
