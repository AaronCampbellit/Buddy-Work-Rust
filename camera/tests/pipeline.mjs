import { spawn } from 'node:child_process';
import { once } from 'node:events';
import assert from 'node:assert/strict';
const exe=process.argv[2] || 'C:\\Program Files\\Buddy Camera\\BuddyCameraHost.exe';
function start(args){
 const p=spawn(exe,args,{stdio:'pipe',windowsHide:true});let buffer='',messages=[],waiters=[];
 p.stdout.on('data',chunk=>{buffer+=chunk;let n;while((n=buffer.indexOf('\n'))>=0){const line=buffer.slice(0,n);buffer=buffer.slice(n+1);let r;try{r=JSON.parse(line)}catch{continue}const waiter=waiters.shift();if(waiter)waiter(r);else messages.push(r);}});
 p.stderr.pipe(process.stderr);
 return {p,next(){if(messages.length)return Promise.resolve(messages.shift());return new Promise((resolve,reject)=>{const timer=setTimeout(()=>{p.kill();reject(new Error('Native response timeout: '+args.join(' ')))},20000);waiters.push(r=>{clearTimeout(timer);resolve(r)})})},command(s){p.stdin.write(s+'\n');return this.next();}};
}
async function probe(){const r=start(['--probe','8']);const items=[];try{let first=await r.next();assert.equal(first.ok,true,JSON.stringify(first));for(let i=0;i<8;i++){let f=await r.next();assert.equal(typeof f.hash,'string',JSON.stringify(f));items.push(f);}for(let i=1;i<items.length;i++)assert(items[i].timestamp>items[i-1].timestamp,'timestamps must increase');return {mode:first.probeMode,frames:items};}finally{r.p.kill();}}
for(const mode of [[640,480,30,1],[1920,1080,60000,1001],[3840,2160,60,1],[1920,1080,120,1]]){
 const h=start(['--test',...mode.map(String)]);
 try {
  const initial=await h.next();assert.equal(initial.ok,true,JSON.stringify(initial));await new Promise(r=>setTimeout(r,400));
  const live=await probe();assert.equal(live.mode.width,mode[0]);assert.equal(live.mode.height,mode[1]);assert.equal(live.mode.numerator*mode[3],mode[2]*live.mode.denominator);assert(new Set(live.frames.map(f=>f.hash)).size>1,'live frames must change');assert(live.frames.every(f=>f.bytes===mode[0]*mode[1]*1.5));
  const freeze=await h.command('freeze');assert.equal(freeze.state,'frozen');const frozen=await probe();assert.equal(new Set(frozen.frames.slice(-4).map(f=>f.hash)).size,1,'frozen pixels must remain unchanged');
  const resume=await h.command('resume');assert.equal(resume.ok,true);await new Promise(r=>setTimeout(r,100));const resumed=await probe();assert(new Set(resumed.frames.map(f=>f.hash)).size>1,'resumed frames must change');
  // MFCreateDeviceSource uses exclusive control. Concurrent client sharing is
  // tested separately with a shared-mode client, not two exclusive readers.
  assert.equal((await h.command('stop')).state,'stopped');
  console.log(JSON.stringify({pass:true,mode,liveHashes:live.frames.map(f=>f.hash),frozenHash:frozen.frames[0].hash,timestamps:frozen.frames.map(f=>f.timestamp)}));
 }finally{h.p.stdin.end('stop\n');setTimeout(()=>h.p.kill(),2000).unref();}
}
console.log('PASS: live/freeze/resume, rational formats, frame sizes, timestamps');
// Exercise the real capture path with an independently registered MF input.
// This validates SourceReader passthrough but does not replace a physical UVC test.
const input=start(['--test-input','1920','1080','60000','1001']);
let output;
try {
 assert.equal((await input.next()).ok,true);
 const inventory=start(['--list']);const list=await inventory.next();const camera=list.devices.find(d=>d.name.startsWith('Buddy Test Input'));assert(camera);
 const modeQuery=start(['--modes',camera.id]);const modes=await modeQuery.next();assert(modes.modes.length>0);
 output=start(['--run',camera.id,String(modes.modes[0].index)]);assert.equal((await output.next()).ok,true);await new Promise(r=>setTimeout(r,500));
 const live=await probe();assert(new Set(live.frames.map(f=>f.hash)).size>1);assert.equal(live.mode.width,1920);
 assert.equal((await output.command('freeze')).state,'frozen');assert.equal(new Set((await probe()).frames.slice(-4).map(f=>f.hash)).size,1);
 assert.equal((await output.command('resume')).ok,true);
 // Open a shared reader alongside a controlling reader (Windows 11 24H2 API).
 const controller=start(['--probe','180']);assert.equal((await controller.next()).ok,true);assert.equal(typeof (await controller.next()).hash,'string');
 const shared=start(['--probe','8','--shared']);try {assert.equal((await shared.next()).ok,true);for(let i=0;i<8;i++)assert.equal(typeof(await shared.next()).hash,'string');}finally{shared.p.kill();controller.p.kill();}
 assert.equal((await output.command('stop')).state,'stopped');console.log('PASS: camera enumeration/modes, SourceReader passthrough, freeze/resume, shared second reader');
}finally{output?.p.stdin.end('stop\n');input.p.stdin.end('stop\n');setTimeout(()=>{output?.p.kill();input.p.kill()},2000).unref();}
