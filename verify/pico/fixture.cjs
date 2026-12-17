// Optional host-side verifier. Runs the actual B1 UF2 in rp2040js.
// A reference ADC trace is a virtual instrument. Nothing here opens a hardware device.
'use strict';
const {Simulator}=require('rp2040js');
const {PassiveCheck}=require('./passive-check.cjs');
const fs=require('node:fs'),assert=require('node:assert/strict'),crypto=require('node:crypto');
const sha=b=>crypto.createHash('sha256').update(b).digest('hex');
const rom=Uint32Array.from(JSON.parse(fs.readFileSync(process.argv[2],'utf8')));
assert.equal(sha(Buffer.from(rom.buffer)),'90b31e108faedfa6bbcfcc33ba05dac61e645108cfbbdc385f8dafc71fde44ae','RP2040 boot ROM table');
const image=fs.readFileSync('dist/pico/B1-observer.uf2');
const n=image.length/512;
assert.ok(Number.isInteger(n)&&n>=2&&n<=8192);
const payload=Buffer.alloc(256*n);
for(let i=0;i<n;i++){
 const x=image.subarray(512*i,512*(i+1));
 [0x0a324655,0x9e5d5157,0x2000,0x10000000+256*i,256,i,n,0xe48bff56].forEach((a,j)=>assert.equal(x.readUInt32LE(j*4),a));
 assert.equal(x.readUInt32LE(508),0x0ab16f30);
 x.copy(payload,i*256,32,288);
}
assert.equal(payload.readUInt32LE(256),0x20042000);assert.equal(payload[260]&1,1);
const cases=process.argv.slice(3);
const ppStudy=cases.length===1&&cases[0]==='--pp-survey';
const dir=ppStudy?'reports/pp-fixtures':'reports/firmware';fs.mkdirSync(dir,{recursive:true});
const read=p=>fs.readFileSync('reports/circuits/'+p+'.csv','utf8').trim().split(/\r?\n/).slice(1).map(l=>l.split(',').map(Number));
const wave=read('wave-nominal');
function at(t,col){
 let a=0,b=wave.length-1;
 while(b-a>1){const mid=(a+b)>>1;if(wave[mid][0]>t)b=mid;else a=mid;}
 const x=wave[a],y=wave[b];
 return x[col]+(y[col]-x[col])*(t-x[0])/(y[0]-x[0]);
}
const crc=arr=>{let c=65535;for(const v of arr){c^=v<<8;for(let j=0;j<8;j++)c=65535&((c&32768)?(c<<1)^0x1021:c<<1);}return c;};
let rows=['case,role,seq,t_ms,pins,min_cp,max_cp,pp_code,rail_code,period_us,high_us,pulses,fault,outputs_high,uart_baud'];
const checks=['case,role,instructions,adc_reads,observed_pins,first_low_instruction,last_low_instruction,initial_pulldowns,validated_reports'];
const warnings=new Set();
function run(name,role,study=null){
 const id=study?study.id:name;
 const ev=role==='EVCC';
 const sim=new Simulator(),r=sim.rp2040,c=sim.clock;
 r.loadBootrom(rom);r.flash.set(payload);
 r.core.VTOR=0x10000100;r.core.registers[13]=payload.readUInt32LE(256);r.core.registers[15]=payload.readUInt32LE(260)&~1;
 r.logger={warn:(a,b)=>warnings.add(a+' '+b),error:(a,b)=>{throw new Error(a+' '+b)},debug(){},info(){}};
 const k2=name==='Ccs2',open=name==='Open',bad=name==='Straps';
 const pins=[!ev&&!bad,ev&&!bad,k2||open,!k2,open,open,true,true];
 const pinNumbers=[10,11,6,7,8,9,2,3];
 pinNumbers.forEach((k,i)=>r.gpio[k].setInputValue(pins[i]));
 let mask=pins.reduce((a,v,i)=>a+((v?1:0)<<i),0);
 const eff=name==='Ccs2'?5000:2000;
 const capture=t=>eff+(t%1000);
 const code=v=>Math.round(Math.min(4095,Math.max(0,v*4095/3.3)));
 const pp=study?study.pp:!ev?0.015:open?2.70:k2?2.018:0.9021;
 const halfRail=study?study.halfRail:2.50;
 const bytes=[];let reads=0;
 const controls=[0,1,16,17].map(k=>({pin:r.gpio[k],watch:new PassiveCheck()}));
 let executed=0;
 for(const {pin,watch} of controls){
    watch.observe(pin.value,executed);
    pin.addListener(value=>watch.observe(value,executed));
 }
 r.uart[0].onByte=x=>{
    if(bytes.length%30===0)for(const {watch} of controls)watch.checkReport();
    bytes.push(x);
 };
 const orig=r.adc.onADCRead;
 r.adc.onADCRead=channel=>{
  assert.ok(channel<=2);
  const target=[open?1.72:at(capture(c.micros),ev?4:3),pp,halfRail][channel];
  r.adc.channelValues[channel]=code(target);reads++;
  orig(channel);
 };
 let last=false,next=0;
 while(bytes.length<30*4&&c.micros<350000){
    if(c.micros>=next){
       const value=!open&&at(capture(c.micros),ev?6:5)>1.65;
       if(value!==last){last=value;r.gpio[18].setInputValue(value);}
       next+=0.5;
    }
    const count=r.core.executeInstruction();executed++;c.tick(count*8);
    for(const {pin,watch} of controls)watch.observe(pin.value,executed);
    if(r.core.waiting)throw new Error('unexpected sleep');
 }
 for(const {watch} of controls)watch.checkReport();
 assert.equal(bytes.length,120,'expect four reports');
 const b=Buffer.from(bytes);
 for(let i=0;i<4;i++){
    const cut=b.subarray(i*30,i*30+30);
    const u16=j=>cut.readUInt16LE(j);
    const stats=[12,14,16,18,20,22,24].map(u16);
    const time=cut.readUInt32LE(8);
    assert.equal(time,20+50*i,'unexpected sampling interval');
    const anyHigh=controls.some(({watch})=>watch.highSeen);
    rows.push([id,role,i,time,cut[3],...stats,cut[26],Number(anyHigh),r.uart[0].baudRate].join(','));
    assert.equal(cut.readUInt32LE(4),i);
    assert.equal(cut[3],mask);assert.equal(cut[27],0);assert.equal(u16(28),crc(cut.subarray(0,28)));
    assert.deepEqual([...cut.subarray(0,3)],[66,49,1]);
    if(!open){assert.ok(u16(24)>=40);assert.ok(Math.abs(u16(20)-1000)<15);assert.ok(u16(22)>=32&&u16(22)<=60)}
    else assert.equal(u16(24),0);
    assert.equal(cut[26],0);
 }
 const low=controls.map(c=>c.watch.firstLow);
 checks.push([id,role,executed,reads,controls.length,Math.min(...low),Math.max(...low),
              controls.filter(c=>c.watch.resetSeen).length,bytes.length/30].join(','));
 fs.writeFileSync(dir+'/'+id+'-'+role+'.bin',b);
 console.log(id,role,'calls',reads,'instructions',executed,'trace',rows.at(-1));
}
if(ppStudy){
 // Reuse only the held-out static low-voltage PP values. CP, lock and ready
 // remain fixed to isolate measurement/classification, even for an open PP.
 const csv=fs.readFileSync('reports/parity/verification/sense/pp-inlets.csv','utf8').trim().split(/\r?\n/);
 assert.equal(csv.length,31);
 const head=csv.shift().split(',');
 assert.deepEqual([head[2],head[5],head[9]],['role','rail_V','pp_spice_mV']);
 csv.forEach((line,i)=>{
   const fields=line.split(',');
   assert.equal(fields.length,12);
   const name=fields[2],rail=Number(fields[5]),mv=Number(fields[9]);
   assert.ok(['Ccs1','Ccs2'].includes(name)&&[4.8,5,5.2].includes(rail)&&mv>0&&mv<=rail*1000);
   run(name,'EVCC',{id:'PP'+String(i+1).padStart(2,'0'),pp:mv*0.6/1000,halfRail:rail/2});
 });
}else for(const name of (cases.length?cases:['Ccs1','Ccs2','Open','Straps'])){
 assert.ok(['Ccs1','Ccs2','Open','Straps'].includes(name));
 for(const role of ['EVCC','SECC'])run(name,role);
}
if(!cases.length||ppStudy){
 fs.writeFileSync(dir+'/observation.csv',rows.join('\n')+'\n');
 fs.writeFileSync(dir+'/passive-check.csv',checks.join('\n')+'\n');
 fs.writeFileSync(dir+'/emulator.json',JSON.stringify({sha256:sha(image),model:'rp2040js 1.4.3',startup:'Reset vector. No ROM or USB boot verification.',sys:'125 MHz virtual instruction clock',scope:'4 x 50 ms reports per test. InputPullDown at reset then Low before first report. Observed on simulator notifications and after each instruction.',warnings:[...warnings]},null,2)+'\n');
}
