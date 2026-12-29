import { fileURLToPath, pathToFileURL } from 'node:url';
import { spawn } from 'node:child_process';
import { mkdir } from 'node:fs/promises';
import path from 'node:path';
import assert from 'node:assert/strict';
const root=process.argv[2] || path.dirname(fileURLToPath(import.meta.url));
const { _electron: electron } = await import(pathToFileURL(path.join(root,'buddy-test','node_modules','playwright','index.mjs')).href);
const host='C:\\Program Files\\Buddy Camera\\BuddyCameraHost.exe';
const fixture=spawn(host,['--test-green-input','1280','720','30','1'],{stdio:'pipe',windowsHide:true});
const profile=path.join(root,'qa','effects-profile');
let app;
const errors=[];
async function open(){
 app=await electron.launch({executablePath:path.join(root,'electron-runtime','electron.exe'),args:[path.join(root,'buddy-test'),`--user-data-dir=${profile}`],env:{...process.env,BUDDY_TEST_MODE:'1'},timeout:30000});
 const page=await app.firstWindow();page.on('pageerror',e=>errors.push(e.message));
 await page.locator('.island.compact').click();
 for(let i=0;i<23;i++) await page.getByRole('separator',{name:'Resize Buddy height'}).press('ArrowDown');
 await page.getByRole('button',{name:'Devices',exact:true}).click();
 await page.getByRole('tab',{name:'Camera',exact:true}).click();
 await page.getByRole('button',{name:'Virtual camera',exact:true}).click();
 await page.getByText('Background & standby',{exact:false}).first().click();
 await page.getByLabel('Standby message',{exact:true}).waitFor();
 return page;
}
async function probe(){const p=spawn(host,['--probe','8'],{stdio:'pipe',windowsHide:true});let data='';p.stdout.on('data',c=>data+=c);return await new Promise((resolve,reject)=>{const timer=setTimeout(()=>{p.kill();reject(new Error('probe timeout'))},20000);p.on('exit',code=>{clearTimeout(timer);if(code)reject(new Error(data));else resolve(data.trim().split('\n').map(x=>JSON.parse(x)).filter(x=>x.hash));});});}
async function solidImage(page,color){return Buffer.from(await page.evaluate(color=>{const canvas=document.createElement('canvas');canvas.width=128;canvas.height=72;const ctx=canvas.getContext('2d');ctx.fillStyle=color;ctx.fillRect(0,0,128,72);return canvas.toDataURL('image/png').split(',')[1]},color),'base64');}
async function apply(page){await page.getByRole('button',{name:'Apply changes',exact:true}).click();await page.waitForFunction(()=>document.querySelector('[aria-label="Virtual camera"]')?.textContent.includes('Saved on this device'));}
try{
 await new Promise((resolve,reject)=>{fixture.once('error',reject);fixture.stdout.once('data',chunk=>{const r=JSON.parse(String(chunk).trim());r.ok?resolve():reject(new Error(JSON.stringify(r)));});setTimeout(()=>reject(new Error('fixture timeout')),20000).unref();});
 await mkdir(path.join(root,'qa'),{recursive:true});
 let page=await open();
 await page.getByLabel('Upload background image',{exact:true}).setInputFiles({name:'Ocean blue.png',mimeType:'image/png',buffer:await solidImage(page,'#0000ff')});
 await page.getByText('Ocean blue.png',{exact:true}).waitFor();
 await page.getByLabel('Enable green screen',{exact:true}).check();
 await page.getByLabel('Standby message',{exact:true}).fill('Back shortly — Buddy');
 await apply(page);
 await page.getByLabel('Upload standby image',{exact:true}).setInputFiles({name:'Yellow standby.png',mimeType:'image/png',buffer:await solidImage(page,'#ffff00')});
 await page.getByText('Yellow standby.png',{exact:true}).waitFor();
 const input=await page.getByLabel('Virtual camera input',{exact:true}).locator('option').filter({hasText:'Buddy Test Input'}).getAttribute('value');
 await page.getByLabel('Virtual camera input',{exact:true}).selectOption(input);
 await page.getByLabel('Virtual camera format').locator('option').filter({hasText:'1280'}).waitFor({state:'attached'});
 await page.getByRole('button',{name:'Start virtual camera',exact:true}).click();
 await page.getByRole('button',{name:'Freeze frame',exact:true}).waitFor();
 const keyed=await probe();assert(keyed.at(-1).samples[0][1]>230,'blue uploaded background must reach native output');assert(keyed.at(-1).samples[1][2]>210,'foreground preserved');
 await page.getByRole('button',{name:'Freeze frame',exact:true}).click();
 await page.getByRole('button',{name:'Resume live',exact:true}).waitFor();
 const frozen=await probe();assert.equal(new Set(frozen.slice(-4).map(x=>x.hash)).size,1);
 await page.getByRole('button',{name:'Standby',exact:true}).click();
 await page.waitForFunction(()=>document.querySelector('button[aria-pressed="true"]')?.textContent.includes('Standby'));
 const standby=await probe();assert(standby.at(-1).samples[0][1]<20,'standby uploaded image reaches output');assert.notEqual(standby.at(-1).hash,frozen.at(-1).hash);
 await page.getByLabel('Standby message',{exact:true}).fill('Meeting resumes at 3:30');await apply(page);
 const edited=await probe();assert.notEqual(edited.at(-1).hash,standby.at(-1).hash,'standby text edits render without stopping');
 await page.locator('.buddy-camera-controls').evaluate(el=>{el.scrollTop=0});
 await page.screenshot({path:path.join(root,'qa','buddy-effects-editor.png')});
 await page.getByRole('button',{name:'Resume live',exact:true}).click();
 const resumed=await probe();assert(resumed.at(-1).samples[0][1]>230);assert(new Set(resumed.map(x=>x.hash)).size>1);
 await page.getByRole('button',{name:'Stop output',exact:true}).click();
 await page.getByRole('button',{name:'Start virtual camera',exact:true}).waitFor();
 await app.close();app=undefined;
 page=await open();
 assert.equal(await page.getByLabel('Standby message',{exact:true}).inputValue(),'Meeting resumes at 3:30');
 assert.equal(await page.getByLabel('Enable green screen',{exact:true}).isChecked(),true);
 await page.getByText('Ocean blue.png',{exact:true}).waitFor();await page.getByText('Yellow standby.png',{exact:true}).waitFor();
 await page.getByRole('button',{name:'Remove background image',exact:true}).click();
 await page.waitForFunction(()=>!document.querySelector('[aria-label="Virtual camera"]')?.textContent.includes('Ocean blue.png'));
 assert.equal(await page.getByLabel('Enable green screen',{exact:true}).isChecked(),false);
 assert.deepEqual(errors,[]);
 console.log('PASS: real Buddy uploads -> native chroma key/freeze/standby/resume; live standby edits; persistence across app restart; removal disables key; no page errors');
}finally{if(app)await app.close();fixture.stdin.end('stop\n');setTimeout(()=>fixture.kill(),2000).unref();}
