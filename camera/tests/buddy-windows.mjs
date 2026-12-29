import { fileURLToPath, pathToFileURL } from 'node:url';
import { spawn } from 'node:child_process';
import { mkdir } from 'node:fs/promises';
import path from 'node:path';
import assert from 'node:assert/strict';
const root=process.argv[2] || path.dirname(fileURLToPath(import.meta.url));
const { _electron: electron } = await import(pathToFileURL(path.join(root,'buddy-test','node_modules','playwright','index.mjs')).href);
const host='C:\\Program Files\\Buddy Camera\\BuddyCameraHost.exe';
const fixture=spawn(host,['--test-input','1920','1080','60000','1001'],{stdio:'pipe',windowsHide:true});
let app;
try{
 await new Promise((resolve,reject)=>{fixture.once('error',reject);fixture.stdout.once('data',chunk=>{const r=JSON.parse(String(chunk).trim());r.ok?resolve():reject(new Error(JSON.stringify(r)));});setTimeout(()=>reject(new Error('fixture timeout')),20000).unref();});
 await mkdir(path.join(root,'qa'),{recursive:true});
 app=await electron.launch({executablePath:path.join(root,'electron-runtime','electron.exe'),args:[path.join(root,'buddy-test'),`--user-data-dir=${path.join(root,'qa','profile')}`],env:{...process.env,BUDDY_TEST_MODE:'1'},timeout:30000});
 const page=await app.firstWindow();let errors=[];page.on('pageerror',e=>errors.push(e.message));
 await page.locator('.island.compact').click();
 await page.getByRole('button',{name:'Devices',exact:true}).click();
 await page.getByRole('tab',{name:'Camera',exact:true}).click();
 await page.getByRole('button',{name:'Virtual camera',exact:true}).click();
 await page.getByLabel('Virtual camera input',{exact:true}).locator('option').filter({hasText:'Buddy Test Input'}).waitFor({state:'attached'});
 const input=await page.getByLabel('Virtual camera input',{exact:true}).locator('option').filter({hasText:'Buddy Test Input'}).getAttribute('value');
 await page.getByLabel('Virtual camera input',{exact:true}).selectOption(input);
 await page.getByLabel('Virtual camera format').locator('option').filter({hasText:'1920'}).waitFor({state:'attached'});
 await page.getByRole('button',{name:'Start virtual camera',exact:true}).click();
 await page.getByRole('button',{name:'Freeze frame',exact:true}).waitFor();
 await page.waitForFunction(()=>document.querySelector('[aria-label="Virtual camera"]')?.textContent.includes('Live output'));
 // A native consumer independently reads the output while Buddy owns the producer.
 async function probe(){const p=spawn(host,['--probe','8'],{stdio:'pipe',windowsHide:true});let data='';p.stdout.on('data',c=>data+=c);return await new Promise((resolve,reject)=>{let timer=setTimeout(()=>{p.kill();reject(new Error('probe timeout'))},20000);p.on('exit',code=>{clearTimeout(timer);if(code)reject(new Error(data));else resolve(data.trim().split('\n').map(x=>JSON.parse(x)));});});}
 const live=await probe();assert(new Set(live.filter(x=>x.hash).map(x=>x.hash)).size>1);
 await page.getByRole('button',{name:'Freeze frame',exact:true}).click();
 await page.getByRole('button',{name:'Resume live',exact:true}).waitFor();
 const frozen=await probe();console.log(JSON.stringify({frozenEvidence:frozen}));
 assert.equal(new Set(frozen.filter(x=>x.hash).slice(-4).map(x=>x.hash)).size,1, "Frozen output must stabilize after already-buffered frames drain");
 await page.screenshot({path:path.join(root,'qa','buddy-frozen.png')});
 await page.getByRole('button',{name:'Camera controls',exact:true}).click();
 await page.getByRole('button',{name:'Virtual camera',exact:true}).click();
 await page.getByRole('button',{name:'Resume live',exact:true}).waitFor();
 await page.getByRole('button',{name:'Resume live',exact:true}).click();
 await page.getByRole('button',{name:'Freeze frame',exact:true}).waitFor();
 const resumed=await probe();assert(new Set(resumed.filter(x=>x.hash).map(x=>x.hash)).size>1);
 // Validate Chromium capture and actual WebRTC encode/decode over a local peer connection.
 const rtc = await page.evaluate(async () => {
   await window.buddy.setCameraPreviewAllowed(true);
   const cameras = await navigator.mediaDevices.enumerateDevices();
   const selected = cameras.find(d => d.kind === 'videoinput' && d.label.startsWith('Buddy Camera'));
   if (!selected) throw new Error('Chromium did not enumerate Buddy Camera');
   const stream = await navigator.mediaDevices.getUserMedia({audio:false,video:{deviceId:{exact:selected.deviceId}}});
   const sender = new RTCPeerConnection({iceServers:[]}), receiver = new RTCPeerConnection({iceServers:[]});
   const video = document.createElement('video'); video.muted=true; video.autoplay=true; video.style.display='none'; document.body.append(video);
   const incoming = new Promise(resolve => receiver.ontrack=e=>{video.srcObject=e.streams[0];resolve();});
   sender.onicecandidate=e=>{if(e.candidate) void receiver.addIceCandidate(e.candidate);};
   receiver.onicecandidate=e=>{if(e.candidate) void sender.addIceCandidate(e.candidate);};
   try {
     stream.getTracks().forEach(t=>sender.addTrack(t,stream));
     await sender.setLocalDescription(await sender.createOffer()); await receiver.setRemoteDescription(sender.localDescription);
     await receiver.setLocalDescription(await receiver.createAnswer()); await sender.setRemoteDescription(receiver.localDescription);
     await Promise.race([incoming,new Promise((_,reject)=>setTimeout(()=>reject(new Error('WebRTC track timeout')),10000))]);
     await video.play(); await new Promise(resolve=>setTimeout(resolve,2500));
     const before=[...(await receiver.getStats()).values()].find(x=>x.type==='inbound-rtp'&&x.kind==='video');
     await new Promise(resolve=>setTimeout(resolve,1000));
     const after=[...(await receiver.getStats()).values()].find(x=>x.type==='inbound-rtp'&&x.kind==='video');
     if(!after?.framesDecoded || after.framesDecoded <= (before?.framesDecoded||0)) throw new Error('Remote WebRTC video is not advancing');
     return {capture:stream.getVideoTracks()[0].getSettings(),decodedBefore:before.framesDecoded,decodedAfter:after.framesDecoded,remoteWidth:video.videoWidth,remoteHeight:video.videoHeight};
   } finally {stream.getTracks().forEach(t=>t.stop());sender.close();receiver.close();video.remove();await window.buddy.setCameraPreviewAllowed(false);}
 });
 console.log(JSON.stringify({webRtcLoopback:rtc}));
 await page.getByRole('button',{name:'Stop output',exact:true}).click();
 await page.getByRole('button',{name:'Start virtual camera',exact:true}).waitFor();
 await page.screenshot({path:path.join(root,'qa','buddy-stopped.png')});
 assert.deepEqual(errors,[]);
 console.log(JSON.stringify({pass:true,test:'Buddy Electron -> native input -> virtual camera -> independent native consumer; freeze/resume; panel close/reopen; stop',mode:live[0],errors}));
}finally{if(app)await app.close();fixture.stdin.end('stop\n');setTimeout(()=>fixture.kill(),2000).unref();}
