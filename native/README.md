# Native tryouts

One test page built four ways, at parity: same controls in the same places, same actions, same motion, same three looks
(our glass, the kit's glass, M3 Expressive).

| App | Draws with | How it gets the glass |
|---|---|---|
| `turbo-egui` (`egui/`) | egui on wgpu | on the GPU, directly |
| `turbo-slint` (`slint/`) | Slint | rendered by the core, read back, shown as a picture |
| `turbo-gpui` (`gpui/`) | GPUI (gpui-kit) | same |
| `turbo-blood` (`blood/`) | Blood `pkg/ui`, over the core's C interface | same |

`core/` holds everything they share: state, positions, hit testing, animation and the glass. A frontend forwards input and draws
a list of boxes and text. So this compares each framework's drawing, text, windowing and tooling. It does **not** compare their
own widgets, layout engines, text fields or accessibility: none of those are used.

Known differences: egui's menu glass blurs the controls under it, the other three blur only the card under it. Frame-time
readouts are not comparable (each app paces itself differently, and the read-back costs time). Blood needs
`blood/pkg-ui-linux.patch` (right-click, and a pointer on X11); on Wayland without the cursor-shape protocol use `TURBO_X11=1`.

`RESULTS.md` records everything tested so far, both rounds, and what each was like. `web/` is the earlier web draft (our glass only, not at parity).

Keys: 1, 2, 3 switch looks, Esc closes the menu. CI builds x86-64 Linux and uploads the programs and screenshots.
Regenerate: `node shared/gen-tokens.mjs <turboengine>`, `python3 shared/kit/gen.py <turboengine>`, `node web/build.mjs`.
