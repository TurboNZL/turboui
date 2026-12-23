// Writes shared/tokens.json from a turboengine checkout: every palette, derived by the theme engine itself, as #rrggbb.
// Usage: node shared/gen-tokens.mjs ../turboengine
import fs from 'node:fs'
import path from 'node:path'
import { pathToFileURL } from 'node:url'
const themes = path.resolve(process.argv[2] ?? '../turboengine', 'themes')
const { buildPalette, tokens } = await import(pathToFileURL(path.join(themes, 'dist/engine.js')))
const hex = (triplet) => {
  const [h, s, l] = triplet.match(/[\d.]+/g).map(Number)
  const a = (s / 100) * Math.min(l / 100, 1 - l / 100)
  const f = (n) => { const k = (n + h / 30) % 12; return Math.round(255 * (l / 100 - a * Math.max(-1, Math.min(k - 3, 9 - k, 1)))).toString(16).padStart(2, '0') }
  return `#${f(0)}${f(8)}${f(4)}`
}
const palettes = []
for (const dir of fs.readdirSync(path.join(themes, 'themes'), { withFileTypes: true })) {
  const file = path.join(themes, 'themes', dir.name, 'theme.json')
  if (!dir.isDirectory() || !fs.existsSync(file)) continue
  for (const spec of JSON.parse(fs.readFileSync(file)).palettes ?? []) {
    const t = tokens(buildPalette(spec))
    if (!t.bg) continue
    palettes.push({ id: spec.id, mode: spec.mode, order: spec.order ?? 99, ...Object.fromEntries(Object.entries(t).map(([k, v]) => [k.replace('-', '_'), hex(v)])) })
  }
}
palettes.sort((a, b) => a.order - b.order)
// Liquid Glass numbers, from themes/liquid/style.css and engine/src/effects/liquidGlass.ts
const glass = { blur: 14, saturation: 1.7, brightness: 1.05, fill_dark: 0.34, fill_light: 0.46, clear_fill: 0.05, clear_blur: 2, ior: 1.5, card_radius: 24, menu_radius: 24 }
fs.writeFileSync(new URL('tokens.json', import.meta.url), JSON.stringify({ glass, palettes }, null, 1) + '\n')
console.log(`${palettes.length} palettes`)
