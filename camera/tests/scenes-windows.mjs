import { spawn } from 'node:child_process';
import assert from 'node:assert/strict';
import { mkdtemp, writeFile, rm } from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
const exe=process.argv[2] || 'C:\\Program Files\\Buddy Camera\\BuddyCameraHost.exe';
function start(args){
 const p=spawn(exe,args,{stdio:'pipe',windowsHide:true});let buffer='',messages=[],waiters=[];
 p.stdout.on('data',chunk=>{buffer+=chunk;let n;while((n=buffer.indexOf('\n'))>=0){const line=buffer.slice(0,n);buffer=buffer.slice(n+1);const r=JSON.parse(line);const waiter=waiters.shift();if(waiter)waiter(r);else messages.push(r);}});
 p.stderr.pipe(process.stderr);
 return {p,next(){if(messages.length)return Promise.resolve(messages.shift());return new Promise((resolve,reject)=>{const timer=setTimeout(()=>{p.kill();reject(new Error('Native response timeout: '+args[0]))},20000);waiters.push(r=>{clearTimeout(timer);resolve(r)})})},command(s){p.stdin.write(s+'\n');return this.next();}};
}
const delay=ms=>new Promise(r=>setTimeout(r,ms));
const dir=await mkdtemp(path.join(os.tmpdir(),'buddy-scenes-'));const config=path.join(dir,'scene.txt');
async function settings({name=false,logo='',pip='',screen=false,layout=0}={}){
 const q=JSON.stringify;
 await writeFile(config,`2 0 35 15 30 65280 0 0 1581870 16777215 "" "" "Standby" ${+name} 2 16777215 255 "Presenter" ${+!!logo} 1 20 ${q(logo)} ${+!!pip} ${+screen} -1 3 30 ${layout} ${q(pip)}`);
 return `effects ${q(config)}`;
}
const a=start(['--test-green-input','640','480','30','1','Buddy Test A']);
const b=start(['--test-input','1280','720','60000','1001','Buddy Test B']);
let output,reader;
try {
 assert((await a.next()).ok);assert((await b.next()).ok);
 const inventory=await start(['--list']).next();const ca=inventory.devices.find(d=>d.name.startsWith('Buddy Test A')),cb=inventory.devices.find(d=>d.name.startsWith('Buddy Test B'));assert(ca&&cb);
 for(const device of [ca,cb]){const p=start(['--probe-device',device.id,'1']);console.log(JSON.stringify({device:device.name,mode:await p.next(),frame:await p.next()}));await new Promise(r=>p.p.once('exit',r));}
 output=start(['--run',ca.id,'-1']);assert((await output.next()).ok);
 reader=start(['--probe','1500']);const initial=await reader.next();assert.equal(initial.probeMode.width,640);assert.equal(initial.probeMode.height,480);
 const seen=[];let reading=true;
 const consume=(async()=>{while(reading){const f=await reader.next();assert.equal(f.bytes,640*480*1.5);if(seen.length)assert(f.timestamp>seen.at(-1).timestamp);seen.push(f);}})();
 async function settle(){const n=seen.length;await delay(1500);assert(seen.length>n,'same reader must keep receiving samples');return seen.at(-1);}
 await settle();
 let result=await output.command(`switch ${JSON.stringify(cb.id)} -1`);assert(result.ok,JSON.stringify(result));console.log(JSON.stringify({switchResult:result}));assert.equal(result.mode.width,640);assert.equal(result.mode.numerator,30);let f=await settle();assert.equal(f.samples[1][1],128);
 result=await output.command('switch "missing-camera" -1');assert.equal(result.ok,false);await settle();assert.equal((await output.command('status')).deviceId,cb.id);
 assert((await output.command(await settings({pip:ca.id}))).ok);f=await settle();assert(f.samples[2][2]>210,'colored second-camera foreground inset');assert.equal(f.samples[1][1],128,'primary remains neutral');
 assert((await output.command(await settings({pip:ca.id,layout:1}))).ok);f=await settle();assert(f.samples[0][1]<70,'second input fills presentation');assert.equal(f.samples[2][1],128,'primary in inset');
 assert((await output.command(await settings({name:true}))).ok);f=await settle();assert(f.samples[4][1]>220,'blue name plate visible');
 assert.equal((await output.command('freeze')).state,'frozen');await settle();const frozen=(await settle()).hash;
 assert((await output.command(`switch ${JSON.stringify(ca.id)} -1`)).ok);assert.equal((await settle()).hash,frozen,'switch while frozen retains complete frozen output');
 assert.equal((await output.command('resume')).state,'live');await settle();
 const screens=await start(['--screens']).next();assert(screens.ok);
 if(screens.screens.length){
   result=await output.command(await settings({pip:screens.screens[0].id,screen:true}));
   assert(result.ok,JSON.stringify(result));await settle();console.log('PASS: native display capture through persistent consumer');
 }
 assert((await output.command(await settings())).ok);await settle();
 reading=false;await consume;reader.p.kill();reader=undefined;
 assert(seen.length>50);console.log(JSON.stringify({pass:true,test:'one continuous consumer across different camera formats, failed switch, both PiP layouts, name overlay, frozen switching, display capture',frames:seen.length,first:seen[0].timestamp,last:seen.at(-1).timestamp,output:initial.probeMode}));
 assert.equal((await output.command('stop')).state,'stopped');
} finally {if(reader)reader.p.kill();for(const p of [output,a,b])if(p){p.p.stdin.end('stop\n');setTimeout(()=>p.p.kill(),2000).unref();}await rm(dir,{recursive:true,force:true});}
