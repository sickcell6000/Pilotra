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
assert.equal(sha(image),'136c8429890fe4373ba2284bb34aa95e4a67e75a0689817dcdb91151e782cc23');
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
// Closed, read-only timing check. Ten observations per fixture.
// See TIMING.md. Not a serial device interface or controller.
const k=Number(process.argv[3]);assert.ok(Number.isInteger(k) && k>=0 && k<50);
assert.ok(process.argv.length===4||(process.argv.length===5&&process.argv[4]==='new-lock'));
const moving=process.argv[4]==='new-lock';
const dir=(moving?'reports/lock-':'reports/wait-')+k;fs.mkdirSync(dir);
const startC=(180+k)*1000,startB=startC+150000,frames=10;
const lockAt=startC+30000;
const timeRows=['case,role,k,c_us,'+(moving?'lock_us':'b_us')+',seq,t_ms,first_notify_us,last_notify_us'];
const ppm=fs.readFileSync('reports/parity/verification/sense/pp-inlets.csv','utf8').trim().split(/\r?\n/).slice(1).map(x=>x.split(','));
const codeFor=n=>{
 const rows=ppm.filter(q=>q[2]===n&&q[3]==='baseline'&&q[4]===(n==='Ccs1'?'150':'1500')&&q[5]==='5');
 assert.equal(rows.length,1);
 return Number(rows[0][9])*0.6/1000;
};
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
function run(name,role){
 const id=name+'-'+String(k).padStart(2,'0');
 const arrived=[];
 const ev=role==='EVCC';
 const sim=new Simulator(),r=sim.rp2040,c=sim.clock;
 r.loadBootrom(rom);r.flash.set(payload);
 r.core.VTOR=0x10000100;r.core.registers[13]=payload.readUInt32LE(256);r.core.registers[15]=payload.readUInt32LE(260)&~1;
 r.logger={warn:(a,b)=>warnings.add(a+' '+b),error:(a,b)=>{throw new Error(a+' '+b)},debug(){},info(){}};
 const k2=name==='Ccs2',open=name==='Open',bad=name==='Straps';
 const pins=[!ev&&!bad,ev&&!bad,k2||open,!k2,moving||open,open,true,true];
 // This is a synthetic sensor input only. Pilot C remains steady during lock qualification.
 let lockSeen=false;
 const pinNumbers=[10,11,6,7,8,9,2,3];
 pinNumbers.forEach((k,i)=>r.gpio[k].setInputValue(pins[i]));
 let mask=pins.reduce((a,v,i)=>a+((v?1:0)<<i),0);
 const capture=t=>(t>=startC&&(moving||t<startB)?5000:2000)+(t%1000);
 const code=v=>Math.round(Math.min(4095,Math.max(0,v*4095/3.3)));
 const pp=ev?codeFor(name):0.015;
 const halfRail=2.50;
 const bytes=[];let reads=0;
 const controls=[0,1,16,17].map(k=>({pin:r.gpio[k],watch:new PassiveCheck()}));
 let executed=0;
 for(const {pin,watch} of controls){
    watch.observe(pin.value,executed);
    pin.addListener(value=>watch.observe(value,executed));
 }
 r.uart[0].onByte=x=>{
    if(bytes.length%30===0)for(const {watch} of controls)watch.checkReport();
    arrived.push(c.micros);bytes.push(x);
 };
 const orig=r.adc.onADCRead;
 r.adc.onADCRead=channel=>{
  assert.ok(channel<=2);
  const target=[open?1.72:at(capture(c.micros),ev?4:3),pp,halfRail][channel];
  r.adc.channelValues[channel]=code(target);reads++;
  orig(channel);
 };
 let last=false,next=0;
 while(bytes.length<30*frames&&c.micros<660000){
    if(moving&&!lockSeen&&c.micros>=lockAt){
       r.gpio[8].setInputValue(false);
       lockSeen=true;
    }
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
 assert.equal(bytes.length,frames*30,'expect ten reports');
 assert.equal(lockSeen,moving);
 const b=Buffer.from(bytes);
 for(let i=0;i<frames;i++){
    const cut=b.subarray(i*30,i*30+30);
    const u16=j=>cut.readUInt16LE(j);
    const stats=[12,14,16,18,20,22,24].map(u16);
    const time=cut.readUInt32LE(8);
    timeRows.push([name,role,k,startC,moving?lockAt:startB,i,time,arrived[30*i].toFixed(5),arrived[30*i+29].toFixed(5)].join(','));
    assert.ok(Math.abs(time-(20+50*i))<=3,'unexpected report timestamp');
    const anyHigh=controls.some(({watch})=>watch.highSeen);
    rows.push([id,role,i,time,cut[3],...stats,cut[26],Number(anyHigh),r.uart[0].baudRate].join(','));
    assert.equal(cut.readUInt32LE(4),i);
    if(moving){
       assert.ok(cut[3]===mask||cut[3]===(mask&~16));
       if(time*1000+1000<lockAt)assert.equal(cut[3],mask);
       if(time*1000>lockAt)assert.equal(cut[3],mask&~16);
    }else assert.equal(cut[3],mask);
    assert.equal(cut[27],0);assert.equal(u16(28),crc(cut.subarray(0,28)));
    assert.deepEqual([...cut.subarray(0,3)],[66,49,1]);
    if(!open){assert.ok(u16(24)>=40);assert.ok(Math.abs(u16(20)-1000)<15);assert.ok(u16(22)>=32&&u16(22)<=60)}
    else assert.equal(u16(24),0);
    if(moving&&cut[26]===2){
       assert.ok(time*1000<=lockAt && time*1000+51000>=lockAt);
       assert.equal(cut[3],mask);
    }else assert.equal(cut[26],0);
 }
 const low=controls.map(c=>c.watch.firstLow);
 checks.push([id,role,executed,reads,controls.length,Math.min(...low),Math.max(...low),
              controls.filter(c=>c.watch.resetSeen).length,bytes.length/30].join(','));
 fs.writeFileSync(dir+'/'+id+'-'+role+'.bin',b);
 console.log(id,role,'calls',reads,'instructions',executed,'trace',rows.at(-1));
}

for(const name of ['Ccs1','Ccs2'])for(const role of ['EVCC','SECC'])run(name,role);
for(const [file,lines] of [['observations',rows],['passive',checks],['timestamps',timeRows]]){
 fs.writeFileSync(dir+'/'+file+'.csv',lines.join('\n')+'\n',{flag:'wx'});
}
fs.writeFileSync(dir+'/warnings.json',JSON.stringify([...warnings])+'\n',{flag:'wx'});
