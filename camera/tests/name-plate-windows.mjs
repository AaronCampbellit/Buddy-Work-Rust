import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { mkdir, writeFile } from 'node:fs/promises';
import path from 'node:path';
import assert from 'node:assert/strict';
const run = promisify(execFile);
const exe = path.resolve(process.argv[2] || 'out/BuddyCameraHost.exe');
const root = path.resolve(process.argv[3] || 'work/name-plate-qa');
await mkdir(root, {recursive:true});
async function render(text, corner = 0) {
  const file = path.join(root, 'name.txt');
  await writeFile(file, [3,0,35,15,30,65280,0,0,1581870,16777215,'""','""','""',1,corner,16777215,16711680,JSON.stringify(text),0,1,15,'""',0,0,-1,3,30,0,'""',0,0].join(' '));
  const {stdout} = await run(exe, ['--preview',file,'0'], {windowsHide:true,maxBuffer:4*1024*1024,timeout:20000});
  const result = JSON.parse(stdout); assert(result.ok, stdout);
  const bmp = Buffer.from(result.preview.split(',')[1],'base64');
  const width = bmp.readUInt32LE(18), height = -bmp.readInt32LE(22), offset = bmp.readUInt32LE(10), stride = (width*3+3)&~3;
  let left=width, right=-1, top=height, bottom=-1;
  for(let y=0;y<height;y++)for(let x=0;x<width;x++) {
    const i=offset+y*stride+x*3;
    if(bmp[i+2]>100 && bmp[i+1]<80 && bmp[i]<80) {left=Math.min(left,x);right=Math.max(right,x);top=Math.min(top,y);bottom=Math.max(bottom,y);}
  }
  assert(right>=left,'Rendered plate must be present');
  return {left,top,right,bottom,width:right-left+1,height:bottom-top+1,bmp};
}
const short=await render('Aaron'), full=await render('Aaron Campbell'), narrow=await render('iiii'), wide=await render('WWWW');
assert(short.width<250,'Short name must not retain the previous 60% canvas-wide plate');
assert(full.width>short.width+50,'Plate expands for a longer name');
assert(wide.width>narrow.width+30,'Width follows measured glyphs, not character count');
assert.equal(short.height,full.height,'Readable font size and padding stay consistent');
for(const corner of [1,2,3]) {
  const plate=await render('Aaron',corner);
  assert.equal(plate.width,short.width); assert.equal(plate.height,short.height);
  assert(corner%2 ? plate.left>480 : plate.left<30);
  assert(corner>=2 ? plate.top>270 : plate.top<30);
}
const long=await render('W'.repeat(120));
assert(long.width<=936 && long.left>=10 && long.right<950,'Long captions stay inside output margins');
assert(long.height<short.height,'Long captions fit the full text with a smaller font');
await writeFile(path.join(root,'generated-name-plate.bmp'),short.bmp);
console.log(JSON.stringify({pass:true,short:{width:short.width,height:short.height},full:{width:full.width,height:full.height},long:{width:long.width,height:long.height},test:'Measured text, normal font height, all four corners, fitted long-caption rendering'}));
