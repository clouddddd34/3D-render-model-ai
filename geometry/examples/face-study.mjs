// Bundle the local Rust benchmark into a portable comparison. No network or GLB loader required.
import { readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import assert from 'node:assert/strict'

const dir = process.argv[2]
if (!dir) throw Error('Usage: node geometry/examples/face-study.mjs path-to-study-directory')
const data = {}
for (const name of ['standard','high','ultra']) {
  const stats = JSON.parse(readFileSync(join(dir, name, 'stats.json')))
  assert.equal(stats.length, 4)
  const images = {}
  for (const yaw of [0,35,-35]) for (const layer of ['color','clay','wire']) {
    const key = yaw + '-' + layer
    const bytes = readFileSync(join(dir, name, key + '.png'))
    assert.equal(bytes.readUInt32BE(16),384)
    assert.equal(bytes.readUInt32BE(20),384)
    images[key] = 'data:image/png;base64,' + bytes.toString('base64')
  }
  data[name] = {images,stats}
}

const template = readFileSync(new URL('face-study.html', import.meta.url),'utf8')
writeFileSync(join(dir,'face-study.html'),template.replace('/*DATA*/', () =>
  JSON.stringify(data).replaceAll('<','\\u003c')), {flag:'wx'})
