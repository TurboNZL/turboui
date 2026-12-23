# Native tryouts

One small page (controls, list, themed menu) built several ways from the same data: `shared/tokens.json` (generated from turboengine),
`shared/motion.json` (Liquid's timings), `shared/glass.wgsl` (our glass) and `shared/kit/kit.frag` (the kit's own shader, MIT).

| Folder | Looks | Right-click menu |
|---|---|---|
| `rust/` (winit + wgpu + egui) | our glass, kit glass, M3 Expressive (keys 1, 2, 3) | yes |
| `slint/` | M3 Expressive | yes, on empty space |
| `blood/` (Blood `pkg/ui`) | M3 Expressive | no: a Menu button (`pkg/ui` gets no right-clicks on desktop) |
| `web/` (the web draft, WebGPU) | our glass | yes |

Not ported: the kit's buttons, sliders and menu morph (only its card and menu glass), and its reduced-resolution frost pass, so its frame
time here is higher than it need be. CI builds x86-64 Linux and uploads the programs and screenshots.

Regenerate: `node shared/gen-tokens.mjs <turboengine>`, `python3 shared/kit/gen.py <turboengine>`, `node blood/gen.mjs`, `node web/build.mjs`.
