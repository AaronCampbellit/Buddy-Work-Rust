import { fileURLToPath, pathToFileURL } from 'node:url';
import { spawn } from 'node:child_process';
import { mkdir } from 'node:fs/promises';
import path from 'node:path';
import assert from 'node:assert/strict';
const root=process.argv[2] || path.dirname(fileURLToPath(import.meta.url));
const { _electron: electron } = await import(pathToFileURL(path.join(root,'buddy-test','node_modules','playwright','index.mjs')).href);
const host='C:\\Program Files\\Buddy Camera\\BuddyCameraHost.exe';
function fixture(args){const p=spawn(host,args,{stdio:'pipe',windowsHide:true});return {p,ready:new Promise((resolve,reject)=>{p.once('error',reject);p.stdout.once('data',chunk=>{const r=JSON.parse(String(chunk).trim());r.ok?resolve():reject(new Error(JSON.stringify(r)));});setTimeout(()=>reject(new Error('fixture timeout')),20000).unref();})};}
const a=fixture(['--test-green-input','640','480','30','1','Buddy Studio A']);
const b=fixture(['--test-input','1280','720','60000','1001','Buddy Studio B']);
const profile=path.join(root,'qa',`studio-profile-${Date.now()}`);let app;const errors=[];
async function open(){
 app=await electron.launch({executablePath:path.join(root,'electron-runtime','electron.exe'),args:[path.join(root,'buddy-test'),`--user-data-dir=${profile}`],env:{...process.env,BUDDY_TEST_MODE:'1'},timeout:30000});
 const page=await app.firstWindow();page.setDefaultTimeout(30000);page.on('pageerror',e=>errors.push(e.message));
 await page.locator('.island.compact').click();
 for(let i=0;i<24;i++)await page.getByRole('separator',{name:'Resize Buddy height'}).press('ArrowDown');
 await page.getByRole('button',{name:'Devices',exact:true}).click();await page.getByRole('tab',{name:'Camera',exact:true}).click();await page.getByRole('button',{name:'Virtual camera',exact:true}).click();
 await page.locator('summary').filter({hasText:'Saved scenes'}).waitFor();return page;
}
async function probe(){const p=spawn(host,['--probe','8'],{stdio:'pipe',windowsHide:true});let data='';p.stdout.on('data',c=>data+=c);return new Promise((resolve,reject)=>{const timer=setTimeout(()=>{p.kill();reject(new Error('probe timeout'))},20000);p.on('exit',code=>{clearTimeout(timer);code?reject(new Error(data)):resolve(data.trim().split('\n').map(x=>JSON.parse(x)).filter(x=>x.hash));});});}
async function apply(page,screen=false){await page.getByRole('button',{name:screen?'Apply & share display':'Apply changes',exact:true}).click();await page.waitForFunction(()=>document.querySelector('[aria-label="Virtual camera"]')?.textContent.includes('Saved on this device'));}
async function expand(page,title){const summary=page.locator('summary').filter({hasText:title});if(!await summary.evaluate(el=>el.parentElement.open))await summary.click();}
try {
 await Promise.all([a.ready,b.ready]);await mkdir(path.join(root,'qa'),{recursive:true});let page=await open();
 const select=page.getByLabel('Virtual camera input',{exact:true});
 const ca=await select.locator('option').filter({hasText:'Buddy Studio A'}).getAttribute('value'),cb=await select.locator('option').filter({hasText:'Buddy Studio B'}).getAttribute('value');assert(ca&&cb);
 await select.selectOption(ca);await page.getByRole('button',{name:'Start virtual camera',exact:true}).click();await page.getByRole('button',{name:'Freeze frame',exact:true}).waitFor();
 await page.evaluate(()=>window.buddy.setCameraPreviewAllowed(true));
 let identity;
 for(let i=0;i<40&&!identity;i++){identity=await page.evaluate(async()=>(await navigator.mediaDevices.enumerateDevices()).find(d=>d.kind==='videoinput'&&d.label.startsWith('Buddy Camera'))?.deviceId);if(!identity)await new Promise(r=>setTimeout(r,500));}
 assert(identity,JSON.stringify(await page.evaluate(async()=>(await navigator.mediaDevices.enumerateDevices()).map(d=>({kind:d.kind,label:d.label})))));
 console.log('Checking live camera switching');await select.selectOption(cb);await page.waitForFunction(id=>document.querySelector('[aria-label="Virtual camera input"]').value===id,cb);
 let samples=await probe();assert.equal(samples.at(-1).samples[1][1],128);
 console.log('Checking name plate and transparent logo pixels');await expand(page,'Name & logo');await page.getByLabel('Show name plate',{exact:true}).check();await page.getByLabel('Name plate text',{exact:true}).fill('Buddy Presenter');await page.getByLabel('Name plate background color',{exact:true}).fill('#0000ff');
 const logo=Buffer.from(await page.evaluate(()=>{const c=document.createElement('canvas');c.width=128;c.height=128;const ctx=c.getContext('2d');ctx.fillStyle='#ff0000';ctx.fillRect(64,0,64,128);return c.toDataURL('image/png').split(',')[1]}),'base64');
 await page.getByLabel('Upload logo image',{exact:true}).setInputFiles({name:'Transparent brand.png',mimeType:'image/png',buffer:logo});await page.getByAltText('Uploaded logo').waitFor();await page.getByLabel('Show logo',{exact:true}).check();await page.getByLabel('Logo size',{exact:true}).fill('20');await apply(page);
 samples=await probe();assert(samples.at(-1).samples[3][2]>220,'logo red pixels arrive');assert(samples.at(-1).samples[4][1]>220,'name plate arrives');
 console.log('Checking saved scenes and second-camera layouts');await expand(page,'Saved scenes');await page.getByLabel('Scene name',{exact:true}).fill('Branded desk');await page.getByRole('button',{name:'Save new scene',exact:true}).click();await page.getByLabel('Saved camera scene').locator('option').filter({hasText:'Branded desk'}).waitFor({state:'attached'});
 const sceneId=await page.getByLabel('Saved camera scene').inputValue();assert(sceneId);
 await expand(page,'Picture-in-picture');await page.getByLabel('Picture-in-picture source',{exact:true}).selectOption(ca);await page.getByLabel('Enable picture-in-picture',{exact:true}).check();await apply(page);
 samples=await probe();assert(samples.at(-1).samples[2][2]>210,'second camera inset reaches output');
 await page.getByLabel('Picture-in-picture layout',{exact:true}).selectOption('presentation');await apply(page);samples=await probe();assert(samples.at(-1).samples[0][1]<70,'presentation fills output');
 await page.getByRole('button',{name:'Load scene',exact:true}).click();await page.waitForFunction(()=>!document.querySelector('[aria-label="Virtual camera"]')?.textContent.includes('Unsaved changes'));samples=await probe();assert.equal(samples.at(-1).samples[1][1],128,'scene restored primary camera');assert.equal(await page.getByLabel('Enable picture-in-picture').isChecked(),false);
 console.log('Checking interactive display capture');await page.getByLabel('Picture-in-picture source type',{exact:true}).selectOption('screen');
 const screenOptions=page.getByLabel('Picture-in-picture source',{exact:true}).locator('option');
 if(await screenOptions.count()>1){await page.getByLabel('Picture-in-picture source',{exact:true}).selectOption({index:1});await page.getByLabel('Enable picture-in-picture').check();await apply(page,true);assert((await probe()).length===8);await page.getByLabel('Enable picture-in-picture').uncheck();await apply(page);}
 const identityAfter=await page.evaluate(async()=>(await navigator.mediaDevices.enumerateDevices()).find(d=>d.kind==='videoinput'&&d.label.startsWith('Buddy Camera'))?.deviceId);assert.equal(identityAfter,identity);
 await page.locator('.buddy-camera-controls').evaluate(el=>{el.scrollTop=0});await page.screenshot({path:path.join(root,'qa','buddy-studio.png')});
 await page.getByRole('button',{name:'Stop output',exact:true}).click();await page.getByRole('button',{name:'Start virtual camera',exact:true}).waitFor();await app.close();app=undefined;
 console.log('Checking scene persistence after restart');page=await open();await expand(page,'Saved scenes');await page.getByLabel('Saved camera scene').selectOption(sceneId);await page.getByRole('button',{name:'Load scene',exact:true}).click();
 await expand(page,'Name & logo');assert.equal(await page.getByLabel('Name plate text',{exact:true}).inputValue(),'Buddy Presenter');await page.getByAltText('Uploaded logo').waitFor();await page.getByRole('button',{name:'Start virtual camera',exact:true}).waitFor();
 await page.getByLabel('Scene name').fill('Updated desk');await page.getByRole('button',{name:'Update scene',exact:true}).click();await page.getByLabel('Saved camera scene').locator('option').filter({hasText:'Updated desk'}).waitFor({state:'attached'});await page.getByRole('button',{name:'Delete scene',exact:true}).click();
 await page.waitForFunction(()=>!document.querySelector('[aria-label="Saved camera scene"]')?.textContent.includes('Updated desk'));assert.deepEqual(errors,[]);
 console.log('PASS: Buddy camera switching; PNG logo and name plate output; scenes save/load/update/delete and restart persistence; both PiP layouts; display capture; stable virtual device identity; no page errors');
} finally {if(app)await app.close();for(const f of [a,b]){f.p.stdin.end('stop\n');setTimeout(()=>f.p.kill(),2000).unref();}}
