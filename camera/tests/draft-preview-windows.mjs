import { spawn, execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { mkdir, writeFile } from 'node:fs/promises';
import path from 'node:path';
import assert from 'node:assert/strict';
const exe=path.resolve(process.argv[2] || 'out/BuddyCameraHost.exe');
const root=path.resolve(process.argv[3] || 'work/draft-preview-qa');await mkdir(root,{recursive:true});
const run=promisify(execFile), label='Buddy Draft QA '+process.pid;
const p=spawn(exe,['--test-input','1920','1080','30','1',label],{windowsHide:true,stdio:'pipe'});
let buffer='',queue=[],waiters=[];
p.stdout.on('data',b=>{buffer+=b;let n;while((n=buffer.indexOf('\n'))>=0){const r=JSON.parse(buffer.slice(0,n));buffer=buffer.slice(n+1);const waiter=waiters.shift();waiter?waiter(r):queue.push(r);}});
const next=()=>queue.length?Promise.resolve(queue.shift()):new Promise((resolve,reject)=>{const timer=setTimeout(()=>reject(Error('Native response timeout')),20000);waiters.push(r=>{clearTimeout(timer);resolve(r);});});
const command=async line=>{p.stdin.write(line+'\n');const r=await next();assert(r.ok,JSON.stringify(r));return r;};
const bmp=r=>{assert(r.preview.length<3*1024*1024);const b=Buffer.from(r.preview.split(',')[1],'base64');assert.equal(b.readUInt32LE(18),960);assert.equal(b.readInt32LE(22),-540);return b;};
async function config(name,{mirrorCamera=0,mirrorOutput=0,title='Draft only',nameEnabled=0}={}){
 const file=path.join(root,name+'.txt');
 await writeFile(file,[3,0,35,15,30,65280,0,0,1581870,16777215,'""','""',JSON.stringify(title),nameEnabled,2,16777215,1581870,'"Readable name"',0,1,15,'""',0,0,-1,3,30,0,'""',mirrorCamera,mirrorOutput].join(' '));return file;
}
try{
 assert((await next()).ok);await new Promise(r=>setTimeout(r,300));await command('freeze');
 const baseline=bmp(await command('preview'));
 const draft=await config('draft',{mirrorCamera:1,nameEnabled:1});
 const edited=bmp(await command(`preview-draft ${JSON.stringify(draft)} 0`));assert.notDeepEqual(edited,baseline);await writeFile(path.join(root,'generated-draft.bmp'),edited);
 assert.deepEqual(bmp(await command('preview')),baseline,'Draft must not alter the live frozen picture');
 const list=JSON.parse((await run(exe,['--list'],{windowsHide:true})).stdout);const device=list.devices.find(d=>d.name.startsWith(label));assert(device);
 const before=(await run(exe,['--probe-device',device.id,'4'],{windowsHide:true,timeout:20000})).stdout.trim().split('\n').map(JSON.parse).filter(f=>f.hash).at(-1).hash;
 const standby=await config('standby',{title:'Unsaved standby text'});
 const standbyDraft=bmp(await command(`preview-draft ${JSON.stringify(standby)} 1`));assert.notDeepEqual(standbyDraft,baseline);
 const after=(await run(exe,['--probe-device',device.id,'4'],{windowsHide:true,timeout:20000})).stdout.trim().split('\n').map(JSON.parse).filter(f=>f.hash).at(-1).hash;
 assert.equal(before,after,'Independent camera consumer must not receive draft changes');
 await command('preview-clear');assert.deepEqual(bmp(await command('preview')),baseline);
 await command(`effects ${JSON.stringify(standby)}`);await command('standby');assert.deepEqual(bmp(await command('preview')),standbyDraft,'Apply publishes exactly the standby preview');
 const flipped=await config('flipped',{title:'Unsaved standby text',mirrorOutput:1});
 const mirror=bmp(await command(`preview-draft ${JSON.stringify(flipped)} 1`));assert.notDeepEqual(mirror,standbyDraft);
 const pixel=(b,x,y)=>[...b.subarray(54+y*2880+x*3,57+y*2880+x*3)];
 for(let y=20;y<520;y+=23)for(let x=20;x<940;x+=29){const a=pixel(standbyDraft,x,y),b=pixel(mirror,959-x,y);a.forEach((v,c)=>assert(Math.abs(v-b[c])<4));}
 console.log('PASS: 960x540 preview; camera and output mirror; draft changes isolated from independent consumer; Apply matches standby preview; clear releases preview state');
 await command('stop');
}finally{p.stdin.end('stop\n');setTimeout(()=>p.kill(),2000).unref();}
