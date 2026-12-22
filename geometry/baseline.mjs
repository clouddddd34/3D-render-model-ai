// Read-only measurements for the two single-primitive Creator3D export layouts.
import { readFileSync } from 'node:fs';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';

function measure(file) {
  const bytes = readFileSync(file);
  assert.equal(bytes.toString('ascii', 0, 4), 'glTF');
  assert.equal(bytes.readUInt32LE(8), bytes.length);
  const end = 20 + bytes.readUInt32LE(12);
  const doc = JSON.parse(bytes.toString('utf8', 20, end));
  const bin = bytes.subarray(end + 8);
  const views = doc.bufferViews;
  assert.equal(doc.meshes.length, 1);
  assert.equal(doc.meshes[0].primitives.length, 1);
  const p = doc.meshes[0].primitives[0];
  const pos = doc.accessors[p.attributes.POSITION];
  const ix = doc.accessors[p.indices];
  assert.equal(pos.componentType, 5126);
  assert.equal(ix.componentType, 5125);
  assert.equal(ix.count % 3, 0);
  const start = a => (views[a.bufferView].byteOffset ?? 0) + (a.byteOffset ?? 0);
  const stride = views[pos.bufferView].byteStride ?? 12;
  const unique = new Set();
  for (let i = 0; i < pos.count; i++) {
    const offset = start(pos) + i * stride;
    unique.add(bin.toString('hex', offset, offset + 12));
  }
  const image = doc.images?.[0];
  const view = image && views[image.bufferView];
  const at = view?.byteOffset ?? 0;
  const texture = view && createHash('sha256').update(bin.subarray(at, at + view.byteLength)).digest('hex');
  const cleanupLayout = views.length === 3 && views[0].byteStride === 32 &&
    doc.accessors[3]?.componentType === 5125 && doc.asset.generator === 'Creator3D';
  return {file, triangles: ix.count / 3, vertices: pos.count,
    repeatedPositionRecords: pos.count - unique.size, cleanupLayout, texture};
}

const files = process.argv.slice(2);
assert(files.length, 'Pass one or more Creator3D GLB paths');
for (const file of files) console.log(JSON.stringify(measure(file)));
const part = JSON.parse(readFileSync(new URL('./examples/collar.json', import.meta.url)));
const nominal = 2 * Math.min(...part.sections_mm.map(s => s.inner_radius));
const inscribed = nominal * Math.cos(Math.PI / part.segments);
console.log({nominalBoreMm: nominal, inscribedBoreMm: inscribed, shortfallMm: nominal - inscribed});
