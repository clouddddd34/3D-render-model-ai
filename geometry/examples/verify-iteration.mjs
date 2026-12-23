// Exercise a real stdio session using only synthetic local lock renders.
// Arguments are the Skeuos executable and a NEW output directory.
import { execFileSync, spawn } from 'node:child_process';
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { createInterface } from 'node:readline';
import { join, resolve } from 'node:path';
import assert from 'node:assert/strict';

const exe = resolve(process.argv[2]);
const dir = resolve(process.argv[3]);
mkdirSync(dir);
const target = JSON.parse(readFileSync(new URL('./lock.json', import.meta.url)));
const profile = rows => ({ ...target, sections: rows.map(([y,x,z,width,depth]) => ({y,x,z,width,depth})) });
const start = profile([[0,-6,4,1,1],[10,0,1,7,4],[20,3,-2,10,6],[34,-1,-3,9,6],[48,0,4,4,3]]);
// Fixed manual comparison from the earlier profile exercise.
const manual = profile([[0,-6.7,3.8,0.75,0.7],[9,0.5,1.9,7.4,3.8],[20,3.3,-1.8,10.9,6.9],
  [32,-1.6,-3.6,9.7,6.6],[41,-3.3,0,6.4,4.9],[48,0,4,4,3]]);

async function session(args, callback) {
  const child = spawn(exe, ['mcp', ...args], {stdio:['pipe','pipe','inherit']});
  const lines = createInterface({input:child.stdout})[Symbol.asyncIterator]();
  let id = 0;
  const send = msg => child.stdin.write(JSON.stringify({jsonrpc:'2.0',...msg})+'\n');
  async function request(method, params) {
    send({id:++id,method,params});
    const reply = JSON.parse((await lines.next()).value);
    assert.equal(reply.id,id);
    assert(!reply.error,JSON.stringify(reply.error));
    return reply.result;
  }
  try {
    await request('initialize',{protocolVersion:'2025-06-18'});
    send({method:'notifications/initialized'});
    return await callback(async (name,params) => {
      const result = await request('tools/call',{name,arguments:params});
      const [meta,...images] = result.content;
      if (result.isError) throw Error(meta.text);
      return {data:JSON.parse(meta.text),images};
    });
  } finally {
    child.stdin.end();
    await lines.return();
  }
}
const image = (name, item) => writeFileSync(join(dir,name+'.png'), Buffer.from(item.data,'base64'));
await session([],async call => {
  const {images}=await call('design_extrusion',target);
  image('front',images[0]);
  image('side',images[1]);
});
const flags=['--share-front',join(dir,'front.png'),'--share-positive-x',join(dir,'side.png'),'--max-steps','4'];
for (const mode of ['manual','automatic','guided']) {
  await session(flags,async call => {
    const baseline=await call('design_extrusion',start);
    let reply=await call('start_iteration',{revision:baseline.data.revision,goal:'Fit a curved 48 mm lock',
      plan:['Match width and depth','Check both outlines and stop on regression'],budget:4,target:0.99});
    while (reply.data.nextStep) {
      const step=reply.data.nextStep;
      const propose=mode!=='automatic' && step===1;
      reply=await call('iteration_step',{step,...(propose?{recipe:manual}:{})});
      if (mode==='manual') reply=await call('iteration_status',{finish:true});
    }
    const {data,images}=reply;
    assert.equal(data.saved,false);
    assert.equal(data.iteration.history[0].checksum,baseline.data.checksum);
    assert.equal(data.iteration.history[data.iteration.bestStep].checksum,data.checksum);
    assert(data.iteration.history.length<=5);
    const path=join(dir,mode+'.json');
    writeFileSync(path,JSON.stringify(data.recipe,null,2));
    writeFileSync(join(dir,mode+'-report.json'),JSON.stringify(data,null,2));
    image(mode+'-front',images[4]);
    image(mode+'-side',images[5]);
    const log=execFileSync(exe,['build',path,join(dir,mode+'.glb')],{encoding:'utf8'});
    assert(log.includes(data.checksum),'Replay mismatch');
    console.log(mode,data.iteration.stopped,'best',data.iteration.bestStep);
    for (const row of data.iteration.history) {
      console.log(row.step,row.reason,...row.scores.map(s=>(100*s.silhouetteIoU).toFixed(2)));
    }
  });
}
