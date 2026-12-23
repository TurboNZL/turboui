# Native tryouts

One small page (controls, list, themed menu) built several ways, from the same tokens (`shared/tokens.json`, generated from turboengine) and,
where the framework allows it, the same glass shader (`shared/glass.wgsl`).

| Folder | What | Glass | Right-click menu |
|---|---|---|---|
| `web/` | The web draft (WebGPU) | yes, the shared shader | yes |
| `rust/` | winit + wgpu + egui | yes, the shared shader | yes |
| `slint/` | Slint markup | no, translucent panels | yes, on empty space |
| `blood/` | Blood `pkg/ui` | no, translucent panels | no: a Menu button (`pkg/ui` gets no right-clicks on desktop) |

CI (`.github/workflows/native.yml`) builds the three native ones for x86-64 Linux and uploads them with screenshots.
Regenerate shared data: `node shared/gen-tokens.mjs <turboengine>`, then `node blood/gen.mjs` and `node web/build.mjs`.
