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
 return {p,next(){if(messages.length)return Promise.resolve(messages.shift());return new Promise((resolve,reject)=>{const timer=setTimeout(()=>{p.kill();reject(new Error('Native response timeout'))},20000);waiters.push(r=>{clearTimeout(timer);resolve(r)})})},command(s){p.stdin.write(s+'\n');return this.next();}};
}
async function probe(){const p=start(['--probe','8']);try{const mode=await p.next();assert(mode.ok,JSON.stringify(mode));let frames=[];for(let i=0;i<8;i++)frames.push(await p.next());for(let i=1;i<frames.length;i++)assert(frames[i].timestamp>frames[i-1].timestamp);return frames;}finally{p.p.kill();}}
const wait=ms=>new Promise(r=>setTimeout(r,ms));
const dir=await mkdtemp(path.join(os.tmpdir(),'buddy-effects-'));
function bmp(w,h,r,g,b){const data=Buffer.alloc(54+w*h*4);data.write('BM');data.writeUInt32LE(data.length,2);data.writeUInt32LE(54,10);data.writeUInt32LE(40,14);data.writeInt32LE(w,18);data.writeInt32LE(h,22);data.writeUInt16LE(1,26);data.writeUInt16LE(32,28);for(let i=54;i<data.length;i+=4){data[i]=b;data[i+1]=g;data[i+2]=r;data[i+3]=255;}return data;}
const blue=path.join(dir,'blue ✓.bmp'),yellow=path.join(dir,'yellow.bmp'),config=path.join(dir,'effects.txt');
await writeFile(blue,bmp(32,64,0,0,255));await writeFile(yellow,bmp(64,64,255,255,0));
const quote=s=>JSON.stringify(s);
async function settings({enabled=1,fit=0,title='',standby=yellow,background=blue}={}){await writeFile(config,`1 ${enabled} 35 15 30 65280 ${fit} 0 1581870 16777215 ${quote(background)} ${quote(standby)} ${quote(title)}`);return `effects ${quote(config)}`;}
function near(actual,expected){assert.equal(actual.length,expected.length);actual.forEach((v,i)=>assert(Math.abs(v-expected[i])<=2,`YUV ${actual} != ${expected}`));}
const fixture=start(['--test-green-input','640','480','30','1']);let output;
try{
 assert.equal((await fixture.next()).ok,true);
 const inventory=start(['--list']);const camera=(await inventory.next()).devices.find(d=>d.name.startsWith('Buddy Test Input'));assert(camera);
 output=start(['--run',camera.id,'-1']);assert.equal((await output.next()).ok,true);await wait(300);
 const original=await probe();near(original.at(-1).samples[0],[173,42,26]);
 assert.equal((await output.command(await settings())).ok,true);await wait(150);
 const keyed=await probe();near(keyed.at(-1).samples[0],[32,240,118]);assert(keyed.at(-1).samples[1][2]>210,'red foreground preserved');
 assert.equal((await output.command('freeze')).state,'frozen');const frozen=await probe();assert.equal(new Set(frozen.slice(-4).map(f=>f.hash)).size,1);
 assert.equal((await output.command(await settings({background:yellow}))).ok,true);const stillFrozen=await probe();assert.equal(stillFrozen.at(-1).hash,frozen.at(-1).hash,'background edits must not change frozen picture');
 assert.equal((await output.command('standby')).state,'standby');const standby=await probe();near(standby.at(-1).samples[0],[219,16,138]);near(standby.at(-1).samples[1],[219,16,138]);
 assert.equal((await output.command(await settings({title:'Back shortly — Buddy'}))).ok,true);const text=await probe();assert.notEqual(text.at(-1).hash,standby.at(-1).hash,'editable standby text reaches output');
 const bad=await output.command(await settings({standby:path.join(dir,'missing.png')}));assert.equal(bad.ok,false);assert.equal((await probe()).at(-1).hash,text.at(-1).hash,'invalid edit preserves previous output');
 assert.equal((await output.command(await settings({fit:1}))).ok,true);
 assert.equal((await output.command('resume')).state,'live');await wait(150);const contain=await probe();near(contain.at(-1).samples[0],[16,128,128]);assert(new Set(contain.map(f=>f.hash)).size>1);
 assert.equal((await output.command(await settings({enabled:0}))).ok,true);await wait(150);near((await probe()).at(-1).samples[0],[173,42,26]);
 assert.equal((await output.command('standby')).state,'standby');assert.equal((await output.command('stop')).state,'stopped');
 console.log('PASS: native chroma key, foreground preservation, fit/crop, freeze after compositing, frozen edits, standby upload/text, invalid edit rollback, resume, disable, timestamps');
}finally{for(const p of [output,fixture])if(p){p.p.stdin.end('stop\n');setTimeout(()=>p.p.kill(),2000).unref();}await rm(dir,{recursive:true,force:true});}
