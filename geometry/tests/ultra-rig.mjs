import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { Vector3 } from 'three'
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js'

// Exercise the actual Three.js skin loader without needing a browser image decoder.
globalThis.self = globalThis
globalThis.createImageBitmap = async () => ({ width: 1, height: 1 })
function glb(path) {
  const bytes = readFileSync(path)
  const end = 20 + bytes.readUInt32LE(12)
  const doc = JSON.parse(bytes.subarray(20, end))
  return { doc, bytes, bin: bytes.subarray(end + 8, end + 8 + doc.buffers[0].byteLength) }
}
const expression = process.argv[2] === '--expressions'
const rig = glb(process.argv[3])
if (!expression) {
  const source = glb(process.argv[2])
  assert.ok(rig.bin.subarray(0, source.bin.length).equals(source.bin))
  for (const key of ['images', 'textures', 'materials']) assert.deepEqual(rig.doc[key], source.doc[key])
}
const { scene, animations } = await new GLTFLoader().parseAsync(Uint8Array.from(rig.bytes).buffer, '')
scene.updateMatrixWorld(true)
const mesh = scene.children.find(o => o.isSkinnedMesh)
assert.equal(mesh.skeleton.bones.length, 15)
if (expression) {
  const { checkExpressions } = await import('./expressions.mjs')
  checkExpressions(mesh, scene, animations)
  if (process.argv.includes('--sample')) process.exit(0)
}
const { position, skinWeight, skinIndex } = mesh.geometry.attributes
const rest = new Vector3(), posed = new Vector3()
const regions = { face: [], negativeXHand: [], positiveXHand: [] }
for (let i = 0; i < position.count; i++) {
  rest.fromBufferAttribute(position, i)
  let sum = 0
  for (let j = 0; j < 4; j++) {
    const w = skinWeight.getComponent(i, j)
    assert.ok(w >= 0 && skinIndex.getComponent(i, j) < 15)
    sum += w
  }
  assert.ok(Math.abs(sum - 1) < 1e-6)
  assert.ok(mesh.getVertexPosition(i, posed).distanceTo(rest) < 1e-6)
  const { x, y, z } = rest
  if (Math.abs(x) < 0.09 && y > 0.7 && y < 0.87 && z > 0.08) regions.face.push(i)
  if (Math.abs(x) > 0.41 && y < 0.04) regions[x < 0 ? 'negativeXHand' : 'positiveXHand'].push(i)
}
for (const [name, ids] of Object.entries(regions)) {
  assert.ok(ids.length > Math.min(100, position.count * 0.005))
  console.log(name, ids.length, 'vertices')
}
// Compare local edge lengths so a moving region cannot pass by collapsing
// onto a single joint. Ignore duplicated UV seam points.
function checkShape(ids) {
  const points = new Map(ids.map(i => [i, mesh.getVertexPosition(i, new Vector3())]))
  const index = mesh.geometry.index.array
  let edges = 0
  for (let t = 0; t < index.length; t += 3) {
    for (let j = 0; j < 3; j++) {
      const a = index[t + j], b = index[t + (j + 1) % 3]
      if (!points.has(a) || !points.has(b)) continue
      const length = rest.fromBufferAttribute(position, a).distanceTo(posed.fromBufferAttribute(position, b))
      if (length < 1e-5) continue
      const ratio = points.get(a).distanceTo(points.get(b)) / length
      assert.ok(ratio > 0.9 && ratio < 1.1, 'edge length ratio ' + ratio)
      edges++
    }
  }
  assert.ok(edges > 100)
}
for (const [bone, axis, angle, moving] of [
  ['positiveXForearm', 'x', -0.8, 'positiveXHand'],
  ['negativeXForearm', 'x', -0.8, 'negativeXHand'],
  ['head', 'y', 0.45, 'face'],
]) {
  const joint = mesh.skeleton.getBoneByName(bone)
  joint.rotation[axis] = angle
  scene.updateMatrixWorld(true)
  for (const [name, ids] of Object.entries(regions)) {
    let max = 0, sum = 0
    for (const i of ids) {
      const delta = mesh.getVertexPosition(i, posed).distanceTo(rest.fromBufferAttribute(position, i))
      max = Math.max(max, delta)
      sum += delta
    }
    if (name === moving) {
      checkShape(ids)
      console.log(bone, 'mean displacement', (sum / ids.length).toFixed(5))
      assert.ok(sum / ids.length > (name === 'face' ? 0.03 : 0.15))
    } else assert.ok(max < 0.001, name + ' drift ' + max)
  }
  joint.rotation[axis] = 0
}

// Fixed sampling windows let us compare pivots without moving the test region with them.
const index = mesh.geometry.index.array
for (const sign of [-1, 1]) {
  const side = sign < 0 ? 'negativeX' : 'positiveX'
  for (const [name, y0, x0, angle] of [
    ['Forearm', 0.28, 0.33, -1.05],
    ['Shin', -0.55, 0.16, 1.05],
  ]) {
    const joint = mesh.skeleton.getBoneByName(side + name)
    joint.rotation.x = angle
    scene.updateMatrixWorld(true)
    const points = new Map()
    let drift = 0, distal = 0, count = 0
    for (let i = 0; i < position.count; i++) {
      rest.fromBufferAttribute(position, i)
      mesh.getVertexPosition(i, posed)
      const travel = rest.distanceTo(posed)
      assert.ok(Number.isFinite(travel))
      const x = rest.x * sign
      if (x < -0.04) drift = Math.max(drift, travel)
      if (Math.abs(rest.y - y0) < 0.115 && Math.abs(x - x0) < 0.125) points.set(i, posed.clone())
      if (name === 'Shin' ? rest.y < -0.89 && x > 0.1 : rest.y < 0.04 && x > 0.41) {
        distal += travel
        count++
      }
    }
    const errors = []
    for (let t = 0; t < index.length; t += 3) {
      for (let j = 0; j < 3; j++) {
        const a = index[t + j], b = index[t + (j + 1) % 3]
        if (!points.has(a) || !points.has(b)) continue
        const length = rest.fromBufferAttribute(position, a).distanceTo(posed.fromBufferAttribute(position, b))
        if (length >= 1e-5) errors.push(Math.abs(points.get(a).distanceTo(points.get(b)) / length - 1))
      }
    }
    errors.sort((a,b) => a-b)
    const p95 = errors[Math.floor(0.95 * errors.length)]
    console.log(side + name, 'p95', p95.toFixed(4), 'max', errors.at(-1).toFixed(4),
      'opposite drift', drift.toFixed(6), 'distal mean', (distal/count).toFixed(4))
    assert.ok(count > Math.min(100, position.count * 0.005) && errors.length > 500)
    assert.ok(drift < 0.001 && distal / count > 0.25)
    const elbow = name === 'Forearm'
    const automatic = process.argv.includes('--auto')
    const limit = automatic ? (elbow ? 0.23 : 0.35) : (elbow ? 0.27 : 0.47)
    assert.ok(p95 < limit, joint.name + ' exceeds deformation limit')
    assert.ok(errors.at(-1) < (automatic ? 0.56 : 0.82))
    joint.rotation.x = 0
  }
}
