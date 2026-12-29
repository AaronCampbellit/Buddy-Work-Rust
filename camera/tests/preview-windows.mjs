import {spawn,execFile} from 'node:child_process';
import {promisify} from 'node:util';
import assert from 'node:assert/strict';
const exe=process.argv[2] || 'C:/Program Files/Buddy Camera/BuddyCameraHost.exe';
const run=promisify(execFile);
const p=spawn(exe,['--test','1920','1080','60000','1001'],{windowsHide:true,stdio:'pipe'});
let buffer='',messages=[],waiters=[];
p.stdout.on('data',b=>{buffer+=b;let n;while((n=buffer.indexOf('\n'))>=0){const r=JSON.parse(buffer.slice(0,n));buffer=buffer.slice(n+1);const next=waiters.shift();next?next(r):messages.push(r);}});
const next=()=>messages.length?Promise.resolve(messages.shift()):new Promise((resolve,reject)=>{const timer=setTimeout(()=>reject(Error('Response timeout')),20000);waiters.push(r=>{clearTimeout(timer);resolve(r);});});
const command=async s=>{p.stdin.write(s+'\n');const r=await next();assert.equal(r.ok,true,JSON.stringify(r));return r;};
function decode(r){assert(r.preview.startsWith('data:image/bmp;base64,'));assert(r.preview.length<3*1024*1024);const bmp=Buffer.from(r.preview.split(',')[1],'base64');assert.equal(bmp.toString('ascii',0,2),'BM');assert.equal(bmp.readUInt32LE(18),960);assert.equal(bmp.readInt32LE(22),-540);assert.equal(bmp.readUInt32LE(2),bmp.length);return bmp;}
try {
 assert.equal((await next()).ok,true);await new Promise(r=>setTimeout(r,300));
 const a=decode(await command('preview'));await new Promise(r=>setTimeout(r,150));const b=decode(await command('preview'));assert.notDeepEqual(a,b);
 await command('freeze');const frozen=decode(await command('preview'));await new Promise(r=>setTimeout(r,150));assert.deepEqual(frozen,decode(await command('preview')));
 await command('standby');assert.notDeepEqual(frozen,decode(await command('preview')));await command('resume');
 // A controlling consumer must continue to open and read output while the
 // preview is repeatedly read directly from the producer.
 const consumer=run(exe,['--probe','12'],{windowsHide:true,timeout:20000});
 for(let i=0;i<12;i++)decode(await command('preview'));
 const frames=(await consumer).stdout.trim().split('\n').map(JSON.parse);assert.equal(frames.filter(f=>f.hash).length,12);
 assert(new Set(frames.filter(f=>f.hash).map(f=>f.hash)).size>1);
 console.log('PASS: bounded BMP preview, live changes, freeze, standby, and simultaneous controlling output consumer');
 await command('stop');
}finally{p.stdin.end('stop\n');setTimeout(()=>p.kill(),2000).unref();}
