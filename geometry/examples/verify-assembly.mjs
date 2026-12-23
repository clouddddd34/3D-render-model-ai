// Verify the nested scene against the flat inspection mesh with an independent GLB reader.
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';
import { Vector3 } from 'three';
import { readFile } from 'node:fs/promises';
import assert from 'node:assert/strict';

async function readModel(path) {
  const file = await readFile(path);
  const loaded = await new GLTFLoader().parseAsync(file.buffer.slice(file.byteOffset, file.byteOffset + file.byteLength), '');
  loaded.scene.updateMatrixWorld();
  const vertices = [];
  const paths = [];
  loaded.scene.traverse(object => {
    if (!object.isMesh) return;
    const ids = object.geometry.index;
    const positions = object.geometry.attributes.position;
    for (let i = 0; i < ids.count; i++) {
      vertices.push(new Vector3().fromBufferAttribute(positions, ids.getX(i)).applyMatrix4(object.matrixWorld));
    }
    const path = [];
    for (let p = object; p !== loaded.scene; p = p.parent) path.unshift(p.name);
    paths.push(path.join('/'));
  });
  return { vertices, paths };
}

const scene = await readModel(process.argv[2]);
const flat = await readModel(process.argv[3]);
assert.equal(scene.paths.length, 5);
assert.equal(new Set(scene.paths.map(p => p.split('/').slice(0,-1).join('/'))).size, 3);
assert.equal(flat.paths.length, 1);
assert.equal(scene.vertices.length, flat.vertices.length);
let error = 0;
scene.vertices.forEach((v, i) => { error = Math.max(error, v.distanceTo(flat.vertices[i]) * 1000); });
assert(error < 0.0001, 'Exported transforms disagree with the flat inspection mesh');
console.log(scene.paths, scene.vertices.length / 3, 'triangles, maximum difference', error, 'mm');
