import * as T from 'three'
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js'
import { celPass, defaultCel, readCel } from '../../frontend/cel.ts'
import { addLighting } from '../../frontend/scene.ts'

async function render() {
  // Use Three's HTMLImageElement path so the page load waits for the GLB texture.
  window.createImageBitmap = undefined
  const bytes = Uint8Array.from(atob(window.rig), c => c.charCodeAt(0))
  const { scene } = await new GLTFLoader().parseAsync(bytes.buffer, '')
  const mesh = scene.children.find(node => node.isSkinnedMesh)
  const { faceCenter, eyeSpacing, skeuosCel } = mesh.userData
  const hair = mesh.userData.hairStyle
  const style = readCel(skeuosCel ?? (hair ? defaultCel : null))
  if (!style || readCel({ ...style, light: Infinity })) throw Error('Invalid lighting settings')
  const width = 384, height = 352
  const renderer = new T.WebGLRenderer({ antialias: true, preserveDrawingBuffer: true })
  renderer.debug.onShaderError = (gl, p, v, f) => {
    throw Error([gl.getProgramInfoLog(p), gl.getShaderInfoLog(v), gl.getShaderInfoLog(f)].join('\n'))
  }
  renderer.setSize(width, height)
  renderer.toneMapping = T.ACESFilmicToneMapping
  renderer.setClearColor(0xe5dfeb)
  addLighting(scene)
  const target = new T.Vector3(...faceCenter)
  if (hair) {
    mesh.geometry.computeBoundingBox()
    target.y = (mesh.geometry.boundingBox.max.y + target.y - 1.75 * eyeSpacing) / 2
  }
  const camera = new T.PerspectiveCamera(24, width/height, 0.01, 20)
  camera.position.copy(target).z += hair ? Math.max(10.45 * eyeSpacing,
    (mesh.geometry.boundingBox.max.y - target.y) * 5.15) : 6.55 * eyeSpacing
  camera.lookAt(target)
  const sheet = document.createElement('canvas')
  sheet.width = width * 3
  sheet.height = height * 2
  const ctx = sheet.getContext('2d')
  const original = mesh.material
  const pass = celPass(mesh, original)
  pass.resize(width, height)
  function draw(slot, settings, turn = 0, blink = 0) {
    mesh.material = settings ? pass.fill : original
    pass.update(settings)
    // For profile and rear inspection, rotate the whole character instead
    // of twisting the neck through an impossible pose.
    const orbit = Math.abs(turn) > 45
    scene.rotation.y = T.MathUtils.degToRad(orbit ? turn : 0)
    mesh.skeleton.getBoneByName('head').rotation.y = T.MathUtils.degToRad(orbit ? 0 : turn)
    mesh.morphTargetInfluences.fill(0)
    for (const name of ['blinkLeft','blinkRight']) mesh.morphTargetInfluences[mesh.morphTargetDictionary[name]] = blink
    renderer.render(scene, camera)
    const x = slot % 3 * width, y = Math.floor(slot / 3) * height
    ctx.drawImage(renderer.domElement, x, y)
    return ctx.getImageData(x, y, width, height).data
  }
  function changed(a,b) {
    let pixels = 0
    for (let i = 0; i < a.length; i += 4) if (Math.abs(a[i+1] - b[i+1]) > 8) pixels++
    return pixels
  }
  const material = draw(0)
  const control = draw(1, defaultCel)
  const bare = draw(2, { ...defaultCel, outline: 0 })
  if (changed(control, bare) < 100) throw Error('Missing outline')
  for (const [key,value] of [['light',55], ['threshold',0.8], ['softness',0.32]]) {
    const variant = draw(2, { ...defaultCel, [key]: value })
    if (changed(control, variant) < 1000) throw Error('No visible change from ' + key)
  }
  const preset = draw(1, style)
  draw(2, { ...style, light: style.light < 0 ? 55 : -55 })
  const open = draw(3, style, -22)
  const half = draw(4, style, -22, 0.5)
  const shut = draw(5, style, -22, 1)
  if (changed(open, half) < 120 || changed(half, shut) < 120) throw Error('Blink did not move')
  if (changed(open, preset) < 3000) throw Error('Head turn did not move')
  if (changed(material, draw(0))) throw Error('Material changed after toggling Cel')
  if (hair) {
    draw(3,style,-30)
    draw(4,style,-68)
    draw(5,style,165)
  }
  pass.dispose()
  renderer.dispose()
  return sheet.toDataURL()
}

const message = document.createElement('pre')
document.body.replaceChildren(message)
render().then(data => { message.textContent = data }, err => { message.textContent = String(err) })
