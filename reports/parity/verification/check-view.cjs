// Test double for this project's locally generated, fixed HTML. No rendering engine.
const {readFileSync}=require("node:fs"), assert=require('node:assert/strict'), vm=require("node:vm");
const path=require('node:path');
const read=(name)=>readFileSync(path.join(__dirname,'..',name),'utf8');
const rec=read('parity.json'),template=read('Pilot-Parity.html');
const embedded=template.split('<script type="application/json" id="records">')[1].split('</script>')[0];
assert.deepEqual(JSON.parse(embedded),JSON.parse(rec));
const records=JSON.parse(rec),ids=[...template.matchAll(/\sid="([a-zA-Z]+)"/g)].map(m=>m[1]);
assert.equal(new Set(ids).size,ids.length);
const script=template.split('<script>')[1].split('</script>')[0];
class Stub{
 constructor(id){this.id=id;this.value="";this.clientWidth=870;this.textContent='';this.dataset={};this.buttons=[];this.html='';}
 querySelectorAll(v){if(v!=="button")throw Error(v);return this.buttons;}
 querySelector(v){return null;}
 setAttribute(k,v){this[k]=v;}
 focus(){}
 getBoundingClientRect(){return {left:0,width:this.clientWidth}}
 set innerHTML(s){
   if(/undefined|NaN|Infinity|\[object Object\]/.test(s))throw Error(this.id+' contains invalid data');
   this.html=s;
   if(this.id==="summary"||this.id==="trace"||this.id==="timingPlot"){
     this.buttons=[...s.matchAll(/<button data-(case|to|sample)="(\d+)"/g)].map(x=>({dataset:{[x[1]]:x[2]},setAttribute(k,v){this[k]=v},focus(){}}));
   }
   if(this.id==="caseSelect")this.value=s.match(/value="([^"]+)"/)[1];
 }
 get innerHTML(){return this.html;}
}
const el=Object.fromEntries(ids.map(id=>[id,new Stub(id)]));
el.records.textContent=rec;
el.protocol.value="Din";
const tabs=[...template.matchAll(/data-page="([a-z]+)"/g)].map(x=>({dataset:{page:x[1]},setAttribute(){}}));
assert.equal(tabs.length,5);
const context={document:{getElementById:x=>el[x],querySelectorAll:()=>tabs},window:{addEventListener:(_,cb)=>context.resize=cb}};
vm.runInNewContext(script,context);
assert.equal(el.summary.buttons.length,22);
let checked=0;
for(const [n,q] of records.cases.entries()){
 tabs[1].onclick();
 el.summary.buttons[n].onclick();
 assert.equal(el.protocol.value,q.standard);assert.equal(el.caseSelect.value,q.run.example);
 assert.equal(el.trace.buttons.length,q.run.turns.length);
 assert.ok(!el.pair.hidden);
 for(const w of [265,345,700,1030]){
   el.plot.clientWidth=w;
   context.resize();
   assert.ok(el.plot.innerHTML.includes('<svg'));
   el.plot.onclick({clientX:0});assert.equal(el.cursor.value,'1');
   el.plot.onclick({clientX:w});assert.equal(Number(el.cursor.value),q.run.turns.length);
 }
 for(let i=0;i<q.run.turns.length;i++){
   el.cursor.oninput({target:{value:String(i+1)}});
   const t=q.run.turns[i];assert.equal(el.stageSelect.value,t.stage);
   assert.ok(el.observation.innerHTML.includes(t.processed_ms.toLocaleString('en-US')+' ms'));
   assert.equal(el.prev.disabled,i===0);assert.equal(el.next.disabled,i+1===q.run.turns.length);
   assert.ok(el.hint.textContent&&!el.hint.textContent.includes('undefined'));
   checked++;
 }
 el.trace.buttons[0].onclick();assert.equal(el.cursor.value,"1");
 el.next.onclick();assert.equal(el.cursor.value,"2");
 el.prev.onclick();assert.equal(el.cursor.value,"1");
 for(const value of new Set(q.run.turns.map(t=>t.stage))){
  el.stageSelect.value=value;el.stageSelect.onchange();
  assert.equal(+el.cursor.value,q.run.turns.findIndex(t=>t.stage===value)+1);
 }
}
for(const b of tabs){b.onclick();assert.equal(tabs.filter(x=>!el[x.dataset.page].hidden).length,1)}
assert.equal(records.timing.length,1584);
let clicks=0;
for(const name of new Set(records.timing.map(x=>x.case))){
 el.timingCase.value=name;el.timingCase.onchange();
 const samples=records.timing.filter(q=>q.case===name);
 assert.equal(samples.length,144);
 const box=el.timingPlot.buttons;
 assert.equal(box.length,144);
 for(const [index,b] of box.entries()){
   b.onclick();
   const q=samples[index],s=el.timingSample.innerHTML;
   assert.equal(b['aria-pressed'],'true');
   assert.equal(box.filter(v=>v['aria-pressed']==="true").length,1);
   assert.ok(s.includes('Request '+q.go*30+' ms')&&s.includes('Reply '+q.back*30+' ms'));
   assert.ok(s.includes((q.energy_mwh/1000).toFixed(3)+' Wh'));
   assert.equal(s.includes('The last reply'),!!q.late);
   assert.equal(s.includes('waited an extra'),!!q.extra);
   assert.equal(s.includes("The charge target was reached first"),q.reason==="AccuFull"&&["StationStop","DriverStop"].includes(name));
   clicks++;
 }
 box[13].onkeydown({key:'ArrowUp',preventDefault(){}});
 assert.equal(box[1]['aria-pressed'],'true');
}
assert.equal(clicks,1584);
console.log('PASS 1584 timing cells for both profiles / 144 timing combinations / keys, detail and notices.');
assert.equal(records.cpSurvey.length,217);
let modes=0;
for(const cap of new Set(records.cpSurvey.map(q=>q[0]))) {
 el.cpLoad.value=String(cap);
 for(const col of [5,6,7,8,9]){
  el.cpMode.value=String(col);el.cpMode.onchange();
  let sum=0;
  const subset=records.cpSurvey.filter(q=>q[0]===cap);
  const bars=[...el.cpBars.innerHTML.matchAll(/<strong>(\d+) \/ 65<\/strong>/g)].map(x=>+x[1]);
  assert.equal(bars.length,7);
  subset.forEach((q,j)=>{sum+=q[col];assert.equal(q[col],bars[j]);});
  assert.ok(el.cpCaption.textContent.includes(String(sum)+' / 455'));
  modes++;
 }
}
assert.equal(modes,155);
console.log("PASS 155 combinations / 1085 CP bars / 31 loads x 5 screening modes.");
assert.equal(checked,1860);
console.log('PASS 22 cases / 1860 selected rows / first-last + group navigation / four plot widths / five report pages. JS-only test double, no browser rendering.');