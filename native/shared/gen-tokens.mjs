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
// M3 Expressive's tonal roles: the same oklch(from accent ...) formulas as themes/themes/expressive/style.css
const lin = (c) => c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4
const gam = (c) => c <= 0.0031308 ? 12.92 * c : 1.055 * c ** (1 / 2.4) - 0.055
const hueOf = (h) => {
  const [r, g, b] = [1, 3, 5].map((i) => lin(parseInt(h.slice(i, i + 2), 16) / 255))
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b), m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b), s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b)
  return Math.atan2(0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s, 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s)
}
const oklch = (L, C, h) => {
  const a = C * Math.cos(h), b = C * Math.sin(h)
  const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3, m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3, s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3
  const rgb = [4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s, -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s, -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s]
  return '#' + rgb.map((c) => Math.round(255 * Math.min(1, Math.max(0, gam(c)))).toString(16).padStart(2, '0')).join('')
}
const ROLES = {
  dark: { pc: [0.40, 0.10, 0], on_pc: [0.93, 0.05, 0], sc: [0.38, 0.035, -25], on_sc: [0.93, 0.05, -25], s1: [0.225, 0.011, 0], s2: [0.27, 0.014, 0], s3: [0.32, 0.018, 0] },
  light: { pc: [0.90, 0.06, 0], on_pc: [0.26, 0.10, 0], sc: [0.91, 0.025, -25], on_sc: [0.28, 0.08, -25], s1: [0.95, 0.007, 0], s2: [0.925, 0.011, 0], s3: [0.90, 0.015, 0] },
}
const m3e = (accent, mode) => Object.fromEntries(Object.entries(ROLES[mode]).map(([k, [L, C, turn]]) => [k, oklch(L, C, hueOf(accent) + turn * Math.PI / 180)]))

const palettes = []
for (const dir of fs.readdirSync(path.join(themes, 'themes'), { withFileTypes: true })) {
  const file = path.join(themes, 'themes', dir.name, 'theme.json')
  if (!dir.isDirectory() || !fs.existsSync(file)) continue
  for (const spec of JSON.parse(fs.readFileSync(file)).palettes ?? []) {
    const t = tokens(buildPalette(spec))
    if (!t.bg) continue
    palettes.push({ m3e: m3e(hex(t.accent), spec.mode), id: spec.id, mode: spec.mode, order: spec.order ?? 99, ...Object.fromEntries(Object.entries(t).map(([k, v]) => [k.replace('-', '_'), hex(v)])) })
  }
}
palettes.sort((a, b) => a.order - b.order)
// Liquid Glass numbers, from themes/liquid/style.css and engine/src/effects/liquidGlass.ts
const glass = { blur: 14, saturation: 1.7, brightness: 1.05, fill_dark: 0.34, fill_light: 0.46, clear_fill: 0.05, clear_blur: 2, ior: 1.5, card_radius: 24, menu_radius: 24 }
fs.writeFileSync(new URL('tokens.json', import.meta.url), JSON.stringify({ glass, palettes }, null, 1) + '\n')
console.log(`${palettes.length} palettes`)
