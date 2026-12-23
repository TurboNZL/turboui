// Inlines the shared tokens, app description and shader into one page: web/dist/index.html
import fs from 'node:fs'
const at = (p) => new URL(p, import.meta.url)
const read = (p) => fs.readFileSync(at(p), 'utf8')
let page = read('draft.html')
for (const [mark, file] of [['TOKENS', 'tokens.json'], ['APP', 'app.json'], ['WGSL', 'glass.wgsl']]) page = page.replace(`/*${mark}*/`, () => read(`../shared/${file}`))
for (const [mark, file] of [['INTER', 'Inter-Regular.ttf'], ['INTERBOLD', 'Inter-SemiBold.ttf']]) page = page.replace(`/*${mark}*/`, () => fs.readFileSync(at(`../shared/fonts/${file}`)).toString('base64'))
fs.mkdirSync(at('dist'), { recursive: true })
fs.writeFileSync(at('dist/index.html'), page)
