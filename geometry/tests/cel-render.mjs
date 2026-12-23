// Browser integration test for the actual Studio shaders. Use a local,
// trusted Skeuos gallery GLB and a disposable browser profile.
import { build } from 'esbuild'
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { execFileSync } from 'node:child_process'

const [, , input, output] = process.argv
if (!input || !output) throw Error('Usage: node geometry/tests/cel-render.mjs cel.glb sheet.png')
const chrome = process.env.CHROME_PATH || 'C:/Program Files/Google/Chrome/Application/chrome.exe'
const { outputFiles } = await build({
  entryPoints: [fileURLToPath(new URL('cel-view.js', import.meta.url))],
  bundle: true, minify: true, write: false, format: 'iife',
})
const dir = mkdtempSync(join(tmpdir(), 'skeuos-cel-'))
try {
  const html = join(dir, 'test.html')
  writeFileSync(join(dir, 'view.js'), outputFiles[0].contents)
  writeFileSync(html, '<!doctype html><meta charset=utf-8><body><script>window.rig="' +
    readFileSync(input).toString('base64') + '"</script><script src="view.js"></script>')
  const dump = execFileSync(chrome, [
    '--headless', '--no-first-run', '--disable-background-networking', '--disable-extensions',
    '--user-data-dir=' + join(dir, 'profile'), '--use-angle=swiftshader', '--enable-unsafe-swiftshader',
    '--virtual-time-budget=30000', '--dump-dom', pathToFileURL(html).href,
  ], { windowsHide: true, encoding: 'utf8', timeout: 90000, maxBuffer: 32 * 1024 * 1024 })
  const result = dump.match(/<pre>(.*?)<\/pre>/s)?.[1]
  if (!result?.startsWith('data:image/png;base64,')) throw Error(result || 'WebGL test did not complete: '+dump.slice(-150))
  writeFileSync(output, Buffer.from(result.split(',')[1], 'base64'), { flag: 'wx' })
  console.log('Verified material fallback, lighting, outlines, blink and turn. Wrote', output)
} finally {
  rmSync(dir, { recursive: true, force: true, maxRetries: 5 })
}
