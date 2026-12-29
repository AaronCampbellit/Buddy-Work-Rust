import {spawn,execFile} from 'node:child_process';
import {promisify} from 'node:util';
import {mkdir,writeFile} from 'node:fs/promises';
import path from 'node:path';
import assert from 'node:assert/strict';
import {randomUUID} from 'node:crypto';
const exe=path.resolve(process.argv[2]||'out/BuddyCameraHost.exe');
const root=path.resolve(process.argv[3]||'work/on-demand-qa');await mkdir(root,{recursive:true});
const physical=process.argv.includes('--physical'),run=promisify(execFile);
const label=physical?'Buddy Camera':'Buddy Camera Demand QA '+randomUUID();
const query=async args=>{const r=await run(exe,args,{windowsHide:true,timeout:25000,maxBuffer:8*1024*1024});const value=JSON.parse(r.stdout.trim().split('\n').at(-1));assert(value.ok,r.stdout);return value;};
let server,buffer='',queue=[],waiters=[],probes=[];const reports={physical};
function attach(p){p.stdout.on('data',chunk=>{buffer+=chunk;let n;while((n=buffer.indexOf('\n'))>=0){const value=JSON.parse(buffer.slice(0,n));buffer=buffer.slice(n+1);const waiter=waiters.shift();waiter?waiter(value):queue.push(value);}});}
const next=()=>queue.length?Promise.resolve(queue.shift()):new Promise((resolve,reject)=>{const timer=setTimeout(()=>reject(Error('Helper response timeout')),20000);waiters.push(r=>{clearTimeout(timer);resolve(r);});});
const command=async line=>{server.stdin.write(line+'\n');const r=await next();assert(r.ok,JSON.stringify(r));return r;};
const wait=ms=>new Promise(r=>setTimeout(r,ms));
const until=async predicate=>{for(let i=0;i<60;i++){const r=await command('status');if(predicate(r))return r;await wait(150);}throw Error('Demand transition timed out: '+JSON.stringify(await command('status')));};
let args;
if(physical){
 const device=(await query(['--list'])).devices.find(d=>d.name.includes('Dell'));assert(device,'Dell webcam must be connected');
 const modes=(await query(['--modes',device.id])).modes;
 const mode=modes.find(m=>m.width===1920&&m.height===1080&&Math.abs(m.numerator/m.denominator-30)<1);assert(mode,'Dell HD native format');
 args=['--run-available',device.id,String(mode.index),'1920','1080','30','1','','1'];reports.input=device.name;
}else args=['--test-persistent-demand','640','360','30','1',label];
const start=async()=>{buffer='';queue=[];waiters=[];server=spawn(exe,args,{windowsHide:true,stdio:'pipe'});attach(server);const r=await next();assert(r.ok,JSON.stringify(r));return r;};
async function watch(deviceId){
 const p=spawn(exe,['--probe-watch',deviceId,'600'],{windowsHide:true,stdio:'pipe'});probes.push(p);
 p.stderr.resume();let data='',last;
 const ready=new Promise((resolve,reject)=>{const timer=setTimeout(()=>reject(Error('Consumer did not receive video')),20000);p.once('error',reject);p.stdout.on('data',chunk=>{data+=chunk;let n;while((n=data.indexOf('\n'))>=0){const r=JSON.parse(data.slice(0,n));data=data.slice(n+1);if(r.ok===false){clearTimeout(timer);reject(Error(JSON.stringify(r)));}if(r.frame!==undefined){last=r;if(r.frame>=5){clearTimeout(timer);resolve();}}}});});
 await ready;return {p,last:()=>last};
}
async function stopProbe(p){if(p.exitCode!==null||p.signalCode!==null)return;const done=new Promise(resolve=>p.once('exit',resolve));p.kill();await done;}
async function stopServer(line){const p=server;const done=new Promise(resolve=>p.once('exit',resolve));p.stdin.end(line+'\n');await done;server=undefined;}
try{
 const initial=await start();assert.equal(initial.state,'idle');assert.equal(initial.captureStarts,0);assert(!initial.capturing);
 let devices=(await query(['--list-all'])).devices;let device=devices.find(d=>d.name.startsWith(label));assert(device,'Persistent device must enumerate while idle');
 await query(['--modes',device.id]);await wait(500);reports.enumeration=await command('status');assert.equal(reports.enumeration.captureStarts,0,'Enumeration and format queries must not capture');
 const a=await watch(device.id);const b=await watch(device.id);
 reports.twoClients=await until(r=>r.capturing&&r.frames>5);assert(reports.twoClients.streamStarts>0,'Windows must load the new Start/Stop protocol source');
 await stopProbe(a.p);await wait(400);reports.oneClient=await command('status');assert(reports.oneClient.capturing&&reports.oneClient.consumers>0,'Other client continues after the first exits');
 await command('camera-off');reports.cameraOff=await until(r=>!r.capturing&&r.state==='disabled');
 const offFrame=b.last().frame;await wait(350);assert(b.last().frame>offFrame,'Camera-off must retain virtual output');
 await command('camera-on');reports.cameraOn=await until(r=>r.capturing&&r.frames>5);
 await stopProbe(b.p);reports.lastClientGone=await until(r=>!r.capturing&&r.consumers===0);assert.equal(reports.lastClientGone.frames,0,'Do not retain frozen/camera frames between sessions');
 await command('preview');reports.preview=await until(r=>r.capturing&&r.previewActive);await command('preview-clear');reports.previewClosed=await until(r=>!r.capturing&&!r.previewActive);
 await stopServer('detach');devices=(await query(['--list-all'])).devices;assert(devices.some(d=>d.id===device.id),'Device remains listed after helper exit');
 await query(['--remove-available',label]);
 devices=(await query(['--list-all'])).devices;assert(!devices.some(d=>d.name.startsWith(label)),'Uninstall/removal must work after the helper has closed');reports.coldRemoval=true;
 reports.restarted=await start();
 devices=(await query(['--list-all'])).devices;device=devices.find(d=>d.name.startsWith(label));assert(device);assert.equal(devices.filter(d=>d.name.startsWith(label)).length,1);assert.equal(reports.restarted.captureStarts,0);assert(!reports.restarted.capturing);assert.equal(reports.restarted.state,'idle');
 const c=await watch(device.id);reports.newSession=await until(r=>r.capturing&&r.frames>5);await stopProbe(c.p);await until(r=>!r.capturing&&r.consumers===0);
 await stopServer('stop');await query(['--remove-available',label]);devices=(await query(['--list-all'])).devices;assert(!devices.some(d=>d.name.startsWith(label)),'Disable must remove the persistent device');
 reports.pass=true;await writeFile(path.join(root,'result.json'),JSON.stringify(reports,null,2));console.log(JSON.stringify({pass:true,physical,tests:['enumeration idle','two clients','client crash cleanup','camera off without device removal','preview demand','persistent helper exit/restart','fresh session','explicit removal'],reports}));
}finally{
 for(const p of probes)await stopProbe(p).catch(()=>{});
 if(server)await stopServer('stop').catch(()=>{});
 await query(['--remove-available',label]).catch(()=>{});
}
