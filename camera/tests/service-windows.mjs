import { fileURLToPath, pathToFileURL } from 'node:url';
import path from 'node:path';
import { spawn } from 'node:child_process';
import assert from 'node:assert/strict';
const root=process.argv[2] || path.dirname(fileURLToPath(import.meta.url));
const { VirtualCameraService } = await import(pathToFileURL(path.join(root,'buddy-test','electron','virtualCameraService.ts')).href);
const fixture=spawn('C:\\Program Files\\Buddy Camera\\BuddyCameraHost.exe',['--test-input','1920','1080','60000','1001'],{stdio:'pipe',windowsHide:true});
const service=new VirtualCameraService();
try {
 await new Promise((yes,no)=>{fixture.once('error',no);fixture.stdout.once('data',c=>{JSON.parse(String(c)).ok?yes():no(new Error(String(c)))});});
 const inventory=await service.request({type:'list'});const device=inventory.devices.find(d=>d.name.startsWith('Buddy Test Input'));assert(device);
 for(let i=0;i<3;i++){
  const r=await service.request({type:'start',deviceId:device.id,modeIndex:-1});assert.equal(r.ok,true,JSON.stringify(r));
  await new Promise(r=>setTimeout(r,350));assert.equal((await service.request({type:'freeze'})).state,'frozen');
  assert.equal((await service.request({type:'resume'})).ok,true);assert.equal((await service.request({type:'stop'})).state,'stopped');
 }
 console.log('PASS: actual Electron service protocol and three immediate stop/start cycles');
}finally{service.stop();fixture.stdin.end('stop\n');setTimeout(()=>fixture.kill(),2000).unref();}
