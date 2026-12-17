// Static consistency + UI logic for the offline observation study.
// Data-only test doubles. No browser, clipboard, device or network access.
'use strict';
const fs=require('node:fs'), assert=require('node:assert/strict');
const vm=require('node:vm'),path=require('node:path');
const read=name=>fs.readFileSync(path.resolve(__dirname,name),'utf8').trim();
const html=read('../../../output/Pilot-Sampling.html');
function csv(name) {
  return read('observer/'+name+'.csv').split(/\r?\n/).slice(1).map(x=>x.split(','));
}
const samples=csv('phase-delay'), cases=csv('pairs-nominal');
assert.equal(samples.length,400);
assert.equal(cases.length,792);
const locks=csv('lock-delay');assert.equal(locks.length,200);
const extended=csv('qualified-nominal');assert.equal(extended.length,256);
const opt=/<option value="([\w-]+)">/g;
const options=[...html.matchAll(opt)].map(x=>x[1]);
assert.equal(options.length,17);
const data=html.match(/<script id="measurements" type="application\/json">([\s\S]*?)<\/script>/)[1];
const nodes=Object.fromEntries([...html.matchAll(/\bid="([\w-]+)"/g)].map(m=>[m[1],{
  events:{},classList:{toggle(k,b){this[k]=b;}},style:{setProperty(k,v){this[k]=v;}},
  addEventListener(k,f){this.events[k]=f;}
}]));
nodes.measurements.textContent=data;
const by=JSON.parse(data);
assert.equal(Object.keys(by.pairs).length,1048);
const elements=['ec','sc','eb','sb'];
for(const node of html.matchAll(/type="range" id="(\w+)" [^>]+value="(\d+)"/g)){
  nodes[node[1]].value=node[2];
}
nodes.locked.value="fresh";nodes.profile.value=options[0];nodes.example.value=options[2];nodes.plug.value=options.at(-2);
const document={getElementById(id){assert.ok(nodes[id],id);return nodes[id];}};
const logic=html.match(/<script>([\s\S]*?)<\/script>/)[1];
vm.runInNewContext(logic,{document},{timeout:2000});
assert.equal(nodes.old.textContent,'Check rejected');
assert.equal(nodes.waited.textContent,'14.76 s');
for(const [plug,role,pos,edge,,,,ns,ticks] of [...samples,...locks]){
  const long=Number(ticks)>4;
  nodes.locked.value=long?"fresh":"fixed";nodes.locked.events.change();
  const id=role[0].toLowerCase()+edge.at(-1).toLowerCase();
  const k=Number(ticks);
  nodes.plug.value=plug;
  nodes[id].value=pos;
  nodes[id].events.input();
  assert.equal(nodes[id+'-time'].textContent,(Number(ns)/1e6).toFixed(3)+' ms → '+k*30+' ms');
  const attrs=nodes[id+'-bar'].style;
  assert.equal(parseFloat(attrs['--actual']),Number(ns)/(long?2400000:1200000));
  assert.equal(attrs['--tick'],((long?12.5:25)*k)+'%');
  assert.equal(nodes[id+'-offset'].textContent,pos+' ms');
}
let checked=0;
for (const plug of ['Ccs1','Ccs2']){
  nodes.plug.value=plug;
  nodes.plug.events.change();
  for(const row of [...cases,...extended]){
    const [standard,example,ec,sc,eb,sb,baseline,finished,delta,held,rejected,turns,reason,meter,normal,off,release]=row;
    const fresh=Number(ec)>4;
    nodes.locked.value=fresh?'fresh':'fixed';nodes.locked.events.change();
    assert.ok(options.includes(example)&&options.includes(standard));
    nodes.profile.value=standard;
    nodes.profile.events.change();
    nodes.example.value=example;
    nodes.example.events.change();
    elements.forEach((id,i)=>{
      const tick=Number([ec,sc,eb,sb][i]);
      const index=(fresh&&id[1]==='c'?by.fresh:by.points)[plug][id].findIndex(q=>q[1]===tick);
      assert.ok(index>=0);nodes[id].value=String(index);nodes[id].events.input();
    });
    assert.equal(nodes.locked.disabled,!by.lockCases.includes(example));
    assert.equal(nodes['ec-x4'].textContent,fresh?240:120);
    const ok=normal==='true', bad=Number(rejected)===1;
    assert.equal(nodes.baseline.textContent,(Number(baseline)/1000).toFixed(2)+' s');
    assert.equal(nodes.waited.textContent,(Number(finished)/1000).toFixed(2)+' s');
    assert.equal(nodes.increase.textContent,delta==='0'?'Same application time':'Extra wait '+delta+' ms');
    assert.equal(nodes.old.classList.bad,bad);
    assert.equal(nodes.old.textContent,!ok?'Did not reach normal stop':bad?'Check rejected':'Check accepted');
    const result=nodes.verdict.textContent;
    assert.ok(!result.includes('undefined')&&result.includes(turns+' rounds')&&result.includes((Number(meter)/1000).toFixed(3)+' Wh'));
    assert.ok(result.startsWith(ok?'Completed normally after waiting':'Protective shutdown as expected'));
    assert.equal(nodes['result-c'].textContent.includes('waits an extra 30 ms'),held==='1');
    assert.equal(nodes['result-b'].textContent.includes('marks the disconnect at 0 ms'),ok);
    assert.equal(off,'true');assert.equal(release,'NOT_VERIFIED');
    assert.ok(reason.length>0);
    checked++;
  }
}
for(const mode of ['fresh','fixed'])for(const name of ['early','reproduce']){
  nodes.locked.value=mode;
  nodes[name].events.click();
  assert.equal(nodes.old.classList.bad,name==='reproduce');
  assert.equal(nodes.example.value,'Demo');
}
console.log('PASS 400 edge observations plus 200 changing lock observations. (792+256) short paired results x 2 harnesses: '+checked+' rendering-state comparisons. Two presets in each lock mode.');
console.log('HTML5 + CSS parsed separately. DOM double only. No live browser rendering or external device.');

