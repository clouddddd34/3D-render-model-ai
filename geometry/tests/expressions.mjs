import assert from 'node:assert/strict'
import { AnimationMixer, Ray, Vector3 } from 'three'

// Sweep only the front facial patch of Ultra. Skip shared vertices (UV
// duplicates included). This detects crossings, not coplanar contact.
function checkCrossings(mesh, ids) {
  const index = mesh.geometry.index.array
  const ray = new Ray(), hit = new Vector3()
  function crosses(a, b) {
    for (let i = 0; i < 3; i++) {
      ray.origin.copy(a[i])
      ray.direction.subVectors(a[(i + 1) % 3], a[i])
      const length = ray.direction.length()
      ray.direction.normalize()
      if (ray.intersectTriangle(...b, false, hit) && hit.distanceTo(ray.origin) > 1e-8 &&
          hit.distanceTo(ray.origin) < length - 1e-8) return true
    }
    return false
  }
  const vertices = []
  const triangles = ids.map(i => {
    const p = [0, 1, 2].map(j => vertices[index[i+j]] ??= mesh.getVertexPosition(index[i+j], new Vector3()))
    const [a,b,c] = p
    return { i, p, left: Math.min(a.x,b.x,c.x), right: Math.max(a.x,b.x,c.x),
      bottom: Math.min(a.y,b.y,c.y), top: Math.max(a.y,b.y,c.y),
      near: Math.max(a.z,b.z,c.z), far: Math.min(a.z,b.z,c.z) }
  }).sort((a,b) => a.left - b.left)
  for (let i = 0; i < triangles.length; i++) {
    const a = triangles[i]
    for (let j = i+1; j < triangles.length && triangles[j].left <= a.right; j++) {
      const b = triangles[j]
      if (b.bottom > a.top || b.top < a.bottom || b.near < a.far || b.far > a.near ||
          a.p.some(p => b.p.some(v => v.distanceToSquared(p) < 1e-16))) continue
      assert.ok(!crosses(a.p,b.p) && !crosses(b.p,a.p), 'Crossing triangles ' + a.i/3 + ' and ' + b.i/3)
    }
  }
}

// Find paired margins by their closed positions, independent of vertex order.
// UV duplicates share a rest position and must not count as lid contacts.
function checkLidContact(mesh, channel) {
  const g = mesh.geometry
  const blink = g.morphAttributes.position[channel]
  const buckets = new Map()
  mesh.morphTargetInfluences.fill(0)
  mesh.morphTargetInfluences[channel] = 1
  let contacts = 0
  for (let i = 0; i < blink.count; i++) {
    const delta = new Vector3().fromBufferAttribute(blink, i)
    if (!delta.lengthSq()) continue
    const rest = new Vector3().fromBufferAttribute(g.attributes.position, i)
    const key = rest.clone().add(delta).toArray().map(Math.fround).join(',')
    const other = buckets.get(key)
    if (other && rest.distanceTo(other.rest) > 1e-6) {
      const a = mesh.getVertexPosition(i, new Vector3())
      const b = mesh.getVertexPosition(other.i, new Vector3())
      assert.ok(a.distanceTo(b) < 1e-8, 'Lid seam separated under head rotation')
      contacts++
    }
    buckets.set(key, { i, rest })
  }
  assert.equal(contacts, 31, 'Both eyelids must meet between the two fixed corners')
}

export function checkExpressions(mesh, scene, animations) {
  const g = mesh.geometry
  const { position, normal } = g.attributes
  const ix = g.index.array
  const names = ['blinkLeft','blinkRight','browRaise','smile','jawOpen',
    'leftLookLeft','leftLookRight','leftLookUp','leftLookDown',
    'rightLookLeft','rightLookRight','rightLookUp','rightLookDown','lipRound','tongueUp']
  assert.deepEqual(mesh.morphTargetInfluences, names.map(() => 0))
  assert.deepEqual(Object.keys(mesh.morphTargetDictionary), names)
  assert.ok(g.morphTargetsRelative)
  const head = mesh.skeleton.getBoneByName('head')
  const relevant = []
  // Only the original facial surface belongs to the crossing test. Layered
  // locks intentionally overlap the scalp and are checked separately below.
  const [bodyVertices,bodyTriangles] = mesh.userData.hairStart ?? [position.count,ix.length/3]
  if (mesh.userData.hairStyle) {
    assert.ok(bodyVertices < position.count && bodyTriangles < ix.length/3)
    const headId = mesh.skeleton.bones.indexOf(head)
    for (let i=bodyVertices;i<position.count;i++) {
      assert.equal(g.attributes.skinIndex.getX(i), headId)
      assert.equal(g.attributes.skinWeight.getX(i), 1)
      for (const a of [...g.morphAttributes.position,...g.morphAttributes.normal]) {
        assert.ok(a.getX(i)===0 && a.getY(i)===0 && a.getZ(i)===0)
      }
    }
    assert.ok(ix.subarray(3*bodyTriangles).every(i=>i>=bodyVertices && i<position.count))
    console.log('Rigid hair',position.count-bodyVertices,'vertices')
  }
  for (let i = 0; i < 3*bodyTriangles; i += 3) {
    const j = ix[i]
    if (position.getY(j) > 0.675 && position.getY(j) < 0.875 &&
        position.getZ(j) > 0.073 && Math.abs(position.getX(j)) < 0.12) relevant.push(i)
  }
  assert.ok(relevant.length > 5000)
  const rest = new Vector3(), delta = new Vector3(), actual = new Vector3(), n = new Vector3()
  for (const [k, name] of names.entries()) {
    const dp = g.morphAttributes.position[k], dn = g.morphAttributes.normal[k]
    assert.equal(dp.count, position.count)
    assert.equal(dn.count, normal.count)
    let moved = 0
    for (let i = 0; i < position.count; i++) {
      delta.fromBufferAttribute(dp, i)
      if (!delta.lengthSq()) continue
      moved++
      rest.fromBufferAttribute(position, i)
      assert.ok(rest.y > 0.62)
      if (k < 2) assert.ok(k === 0 ? rest.x < 0 : rest.x > 0)
      for (const w of [0,0.25,0.5,0.75,1]) {
        mesh.morphTargetInfluences[k] = w
        mesh.getVertexPosition(i, actual)
        assert.ok(actual.distanceTo(rest.clone().addScaledVector(delta, w)) < 1e-6)
        n.fromBufferAttribute(normal,i).addScaledVector(new Vector3().fromBufferAttribute(dn,i),w)
        assert.ok(n.length() > 0.1 && n.length() < 1.0001)
      }
      mesh.morphTargetInfluences[k] = 0
    }
    assert.ok(moved > 100)
    console.log(name, moved, 'moving vertices')
  }
  for (const weights of [[0,0,0,0,0],[1,1,0,0,0],[0,0,0,1,0],[0,0,0,0,1],[0.5,0.5,0.5,0.5,0.5],[1,1,1,1,1],
      [0,0,0,0,1,1,0,1,0,0,1,0,1,1,1],[1,1,1,1,1,0,1,0,1,1,0,1,0,1,1]]) {
    mesh.morphTargetInfluences.fill(0)
    weights.forEach((value,i) => { mesh.morphTargetInfluences[i] = value })
    checkCrossings(mesh, relevant)
  }
  head.rotation.y = 0.42
  scene.updateMatrixWorld(true)
  if (mesh.userData.hairStyle) {
    const joint = mesh.skeleton.bones.indexOf(head)
    for (let i=bodyVertices;i<position.count;i++) {
      const target = rest.fromBufferAttribute(position,i).applyMatrix4(mesh.bindMatrix)
        .applyMatrix4(mesh.skeleton.boneInverses[joint]).applyMatrix4(head.matrixWorld)
        .applyMatrix4(mesh.bindMatrixInverse)
      assert.ok(mesh.getVertexPosition(i,actual).distanceTo(target)<1e-6,'Hair lost contact during turn')
    }
  }
  checkLidContact(mesh, 0)
  checkLidContact(mesh, 1)
  for (const [lo, hi] of mesh.userData.facePanelTriangles.slice(0,2)) {
    for (const i of new Set(ix.slice(3*lo, 3*hi))) {
      mesh.morphTargetInfluences.fill(0)
      mesh.getVertexPosition(i, rest)
      mesh.morphTargetInfluences[0] = mesh.morphTargetInfluences[1] = 1
      assert.ok(rest.distanceTo(mesh.getVertexPosition(i,actual)) < 1e-7)
    }
  }
  mesh.morphTargetInfluences.fill(0)
  head.rotation.y = 0
  scene.updateMatrixWorld(true)
  const clip = animations.find(a => a.name === 'Speech')
  assert.ok(clip && clip.validate() && clip.duration > 0)
  const mixer = new AnimationMixer(scene)
  mixer.clipAction(clip).play()
  let maximum = 0
  for (const time of clip.tracks[0].times) {
    mixer.setTime(time)
    const w = mesh.morphTargetInfluences
    assert.ok(w.every(a => a >= 0 && a <= 1))
    maximum = Math.max(maximum,w[4])
    if (time === 0 || time === clip.duration) assert.ok(w.every(a => a === 0))
  }
  assert.ok(maximum > 0)
  mixer.stopAllAction()
  console.log('Speech clip', clip.duration, 'seconds')
}
