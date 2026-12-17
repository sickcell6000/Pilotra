// Logic-only tests on the generated local contact sheet. No URL is opened.
'use strict';
const assert = require('node:assert/strict');
const path = require('node:path');
const fs = require('node:fs');
const vm = require('node:vm');
const at = name=>fs.readFileSync(path.resolve(__dirname,name),'utf8').trim().replace(/\r\n/g,'\n');
const html=at('../../../output/Pilot-Taiwan.html');
const guide=at('../vendors/TAIWAN.md');
const labels=[...html.matchAll(/aria-controls="([\w-]+)"/g)].map(m=>m[1]);
const nav=labels.map(el);
const choice=el('choice');
function el(id){
 return {id,events:{},addEventListener(k,fn){this.events[k]=fn;},setAttribute(k,v){this[k]=v;}};
}
const items=[...html.matchAll(/<article id="([^"]+)"[^>]*>([\s\S]*?)<\/article>/g)];
const files=["inquiry-tw.txt", "inquiry-validation.txt", "inquiry-integration.txt", "inquiry-tw.txt", "inquiry-tw.txt", "inquiry-tw.txt", "inquiry-assembly.txt", "inquiry-integration.txt", "inquiry-ev-pair.txt", "inquiry-module-en.txt", "inquiry-harness.txt", "inquiry-host.txt"];
const all=items.map(([,name,section],i)=>{
 const a=el(name),fields={};
 for(const id of ['.copy','.save','.hint','textarea'])fields[id]=el(id);
 const value=section.match(/<textarea[^>]*>([\s\S]*?)<\/textarea>/)[1].replaceAll('&#x27;',"'").replaceAll('&quot;','"').replaceAll('&amp;','&');
 assert.equal(value,at('../vendors/'+files[i]));
 if(name==='cyitw')for(const k of ['個人或學術','冷開機','工程審查','請勿投料','不含設計檔'])assert.ok(value.includes(k));
 if(name==='annren')for(const k of ['低壓','不接高壓','原始碼','Rust','最低量'])assert.ok(value.includes(k));
 if(name==='hirose')for(const k of ['C01','C02','C03','C04','CM4002016','DF40C-100DS-0.4V(51)'])assert.ok(value.includes(k));
 if(name==='smtek')for(const k of ['首件','通孔','試配','0.40 mm','CM4'])assert.ok(value.includes(k));
 if(name==='phoenix')for(const k of ['H01','H02','H03','H04','1211606','1105880','1211220','1106637'])assert.ok(value.includes(k));
 Object.assign(fields.textarea,{value,focus(){this.focused=true;},select(){this.selected=true;}});
 a.querySelector=key=>fields[key];
 for(const m of section.matchAll(/href="([^"]+)"/g)){
   assert.ok(m[1].startsWith('https://')&&guide.includes('('+m[1]+')'));
 }
 return a;
});
assert.equal(all.length,12);
assert.deepEqual(all.map(x=>x.id),labels);
assert.deepEqual([...html.matchAll(/<option value="([^"]+)"/g)].map(m=>m[1]),labels);
assert.equal(new Set(all.map(x=>x.querySelector('textarea').value)).size,8);
let active,stored,saved,result,blocked=false;
const document={
 querySelectorAll(q){if(q==='nav button')return nav; assert.equal(q,'article');return all;},
 getElementById(x){assert.equal(x,'choice');return choice;},
 documentElement:{classList:{remove(name){assert.equal(name,'no-js');active=true;}}},
 createElement(x){
   assert.equal(x,'a');
   return {click(){saved=this.download;},remove(){}};
 },
 body:{appendChild(a){assert.equal(a.href,'blob:local');}}
};
const env={
 document,
 URL:{createObjectURL(value){stored=value;return 'blob:local';},revokeObjectURL(v){assert.equal(v,'blob:local');}},
 Blob,
 navigator:{clipboard:{async writeText(s){if(blocked)throw Error('unavailable');result=s;}}},
 setTimeout(cb){cb();}
};
vm.runInNewContext(html.split('<script>')[1].split('</script>')[0],env,{timeout:1000});
function check(k){
 assert.equal(choice.selectedIndex,k);
 nav.forEach((item,i)=>{
  assert.equal(item['aria-pressed'],String(i===k));
  assert.equal(all[i].hidden,i!==k);
 });
}
assert.ok(active);check(0);
(async()=>{
 for(const [i,a] of all.entries()){
   nav[i].events.click();check(i);
   const txt=a.querySelector('textarea');
   const copy=a.querySelector('.copy');
   const hint=a.querySelector('.hint');
   blocked=false;result=null;
   await copy.events.click();
   assert.equal(result,txt.value);assert.match(hint.textContent,/已複製/);
   blocked=true;result=null;
   await copy.events.click();
   assert.equal(result,null);assert.ok(txt.focused&&txt.selected);
   assert.match(hint.textContent,/Ctrl\+C/);
   saved=null;stored=null;
   a.querySelector('.save').events.click();
   assert.equal(saved,'Pilot-'+a.id+'.txt');
   const bytes=Buffer.from(await stored.arrayBuffer());
   assert.equal(bytes.slice(0,3).toString('hex'),'efbbbf');
   assert.equal(bytes.subarray(3).toString('utf8'),txt.value.replace(/\n/g,'\r\n'));
   choice.selectedIndex=(i+4)%all.length;
   choice.events.change();check(choice.selectedIndex);
 }
 console.log('PASS 12 vendor choices / 8 unique inquiry drafts / 12 user-initiated copy, selection fallback and UTF-8 text export checks each.');
 console.log('DOM test double only. No browser rendering, real clipboard, navigation or transmission.');
})().catch(e=>{console.error(e);process.exitCode=1;});
