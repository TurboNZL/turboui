// Liquid Glass, platform agnostic: the same file runs in a browser (WebGPU) and natively (wgpu).
// The lens maths is a port of turboengine themes/engine/src/effects/liquidGlass.ts.
//   fs_scene: the moving backdrop, drawn into a texture
//   fs_blur:  one direction of a separable blur (run twice)
//   fs_glass: shows the backdrop, then up to 8 glass panels over it

struct Panel {
  rect: vec4f,  // x, y, width, height in pixels
  look: vec4f,  // corner radius, fill amount, travelling rim light (0 or 1), opacity
}
struct Frame {
  size: vec4f,      // width, height, time in seconds, pixel scale
  bg: vec4f,        // palette background
  accent: vec4f,    // palette accent
  surface: vec4f,   // palette surface
  material: vec4f,  // saturation, brightness, index of refraction, panel count
  step: vec4f,      // blur direction in pixels (xy)
  panels: array<Panel, 8>,
}

@group(0) @binding(0) var<uniform> u: Frame;
@group(0) @binding(1) var sharp: texture_2d<f32>;
@group(0) @binding(2) var soft: texture_2d<f32>;
@group(0) @binding(3) var smp: sampler;

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
  let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
  return vec4f(p * 2.0 - 1.0, 0.0, 1.0);
}

fn blob(p: vec2f, c: vec2f, r: f32) -> f32 {
  return smoothstep(r, r * 0.82, distance(p, c));
}

@fragment
fn fs_scene(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  let p = pos.xy / u.size.y;
  let w = u.size.x / u.size.y;
  let t = u.size.z * 0.25;
  var c = u.bg.rgb;
  c = mix(c, u.accent.rgb, blob(p, vec2f(w * (0.28 + 0.14 * sin(t)), 0.34 + 0.12 * cos(t * 1.3)), 0.24));
  c = mix(c, u.accent.gbr, blob(p, vec2f(w * (0.72 + 0.10 * cos(t * 0.8)), 0.66 + 0.16 * sin(t * 1.1)), 0.29));
  c = mix(c, u.accent.brg, blob(p, vec2f(w * (0.55 + 0.25 * sin(t * 0.6)), 0.14), 0.13));
  // thin stripes, so the bending at a panel's rim is easy to see
  let s = smoothstep(0.90, 0.96, abs(fract((p.x + p.y * 0.6) * 9.0) - 0.5) * 2.0);
  c = mix(c, vec3f(1.0) - u.bg.rgb, s * 0.22);
  return vec4f(c, 1.0);
}

@fragment
fn fs_blur(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  var sum = vec3f(0.0);
  var total = 0.0;
  for (var i = -12; i <= 12; i++) {
    let x = f32(i) / 6.0;
    let k = exp(-0.5 * x * x);
    let uv = (pos.xy + u.step.xy * f32(i)) / u.size.xy;
    sum += textureSampleLevel(sharp, smp, uv, 0.0).rgb * k;
    total += k;
  }
  return vec4f(sum / total, 1.0);
}

// signed distance to a rounded rectangle and its outward normal
fn rounded(p: vec2f, half: vec2f, r: f32) -> vec3f {
  let q = abs(p) - half + r;
  let o = max(q, vec2f(0.0));
  let d = length(o) + min(max(q.x, q.y), 0.0) - r;
  var n = vec2f(0.0);
  if (q.x > 0.0 && q.y > 0.0) { n = normalize(o); }
  else if (q.x > q.y) { n = vec2f(1.0, 0.0); }
  else { n = vec2f(0.0, 1.0); }
  return vec3f(d, n * sign(p));
}

// how far a ray entering a convex "squircle" bezel is bent (Snell's law)
fn displacement(t: f32, bezel: f32) -> f32 {
  let x = 1.0 - clamp(t, 0.001, 1.0);
  let k = 1.0 - x * x * x * x;
  let height = pow(k, 0.25);
  let slope = x * x * x / pow(k, 0.75);
  let h = bezel * 0.9;
  let a1 = min(atan(slope * h / bezel), radians(86.0));
  let a2 = asin(sin(a1) / u.material.z);
  return (h * 0.5 + h * height) * tan(a1 - a2);
}

// one light on the travelling band: a peak at `at` px, repeating every `period` px
fn glint(x: f32, period: f32, at: f32, width: f32) -> f32 {
  let d = (fract((x - at) / period + 0.5) - 0.5) * period;
  return exp(-pow(d / width, 2.0));
}

// Liquid's "lit texture" that rolls round the rim: two bands of different lengths that drift in and out of step (themes/liquid, lg-belt)
fn belt(x: f32, time: f32) -> f32 {
  let a = x - time * 1130.0 / 56.0;
  let b = x - time * 770.0 / 56.0;
  let one = 0.9 * glint(a, 1130.0, 120.0, 40.0) + 0.5 * glint(a, 1130.0, 566.0, 40.0) + 0.8 * glint(a, 1130.0, 840.0, 45.0);
  let two = 0.55 * glint(b, 770.0, 180.0, 36.0) + 0.7 * glint(b, 770.0, 500.0, 32.0);
  return clamp(one + two, 0.0, 1.0);
}

@fragment
fn fs_glass(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  let uv = pos.xy / u.size.xy;
  var c = textureSampleLevel(sharp, smp, uv, 0.0).rgb;
  let scale = u.size.w;
  let count = u32(u.material.w);
  for (var i = 0u; i < count; i++) {
    let panel = u.panels[i];
    let half = panel.rect.zw * 0.5;
    let s = rounded(pos.xy - panel.rect.xy - half, half, min(panel.look.x, min(half.x, half.y)));
    let inside = clamp(0.5 - s.x, 0.0, 1.0);
    // soft shadow outside
    c *= 1.0 - 0.28 * panel.look.w * exp(-max(s.x, 0.0) / (10.0 * scale)) * (1.0 - inside);
    if (inside <= 0.0) { continue; }
    let depth = -s.x;
    let bezel = clamp(min(panel.rect.z, panel.rect.w) * 0.22, 8.0 * scale, 28.0 * scale);
    var shift = vec2f(0.0);
    if (depth < bezel) { shift = -s.yz * displacement(depth / bezel, bezel); }
    var g = textureSampleLevel(soft, smp, (pos.xy + shift) / u.size.xy, 0.0).rgb;
    let grey = dot(g, vec3f(0.2126, 0.7152, 0.0722));
    g = mix(vec3f(grey), g, u.material.x) * u.material.y;
    g = mix(g, u.surface.rgb, panel.look.y);
    // rim light from the upper left, with a weaker answer on the far side
    let facing = dot(s.yz, normalize(vec2f(-0.62, -0.78)));
    let lobe = 0.1 + 0.9 * pow(max(facing, 0.0), 1.6) + 0.5 * pow(max(-facing, 0.0), 1.6);
    let d = depth / scale;
    let line = exp(-pow(d / 1.05, 2.0)) + 0.16 * exp(-pow(d / 5.0, 2.0));
    g = mix(g, vec3f(1.0), clamp(line * lobe, 0.0, 1.0));
    if (panel.look.z > 0.0 && d < 2.0) {
      // top and bottom edges only, running opposite ways, faded out before the rounded ends
      let x = (pos.x - panel.rect.x) / scale;
      let w = panel.rect.z / scale;
      let ends = clamp(min(x, w - x) / 44.0, 0.0, 1.0);
      let run = select(belt(w - x, u.size.z), belt(x, u.size.z), pos.y < panel.rect.y + half.y);
      g = mix(g, vec3f(1.0), run * ends * panel.look.z);
    }
    c = mix(c, g, inside * panel.look.w);
  }
  return vec4f(c, 1.0);
}
