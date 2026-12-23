// Our glass for Flutter (Impeller only): run over the already blurred backdrop.
#version 460 core
#include <flutter/runtime_effect.glsl>

uniform vec2 uTexture;   // set by the engine: size of what is being filtered
uniform vec4 uPanel;     // the panel in those pixels: x, y, w, h
uniform float uRadius;
uniform float uUnit;
uniform float uFill;
uniform vec3 uSurface;
uniform sampler2D uBack; // set by the engine

out vec4 colour;

void main() {
  vec2 pos = FlutterFragCoord().xy;
  vec2 half_ = uPanel.zw * 0.5;
  vec2 q = pos - uPanel.xy - half_;
  vec2 d = abs(q) - half_ + uRadius;
  float outside = length(max(d, 0.0)) + min(max(d.x, d.y), 0.0) - uRadius;
  vec2 n = (d.x > 0.0 && d.y > 0.0) ? normalize(d) : (d.x > d.y ? vec2(1.0, 0.0) : vec2(0.0, 1.0));
  n *= sign(q);
  float depth = -outside;
  float bezel = clamp(min(uPanel.z, uPanel.w) * 0.22, 8.0 * uUnit, 28.0 * uUnit);
  vec2 shift = vec2(0.0);
  if (depth < bezel) { float t = 1.0 - depth / bezel; shift = -n * t * t * bezel * 0.55; }
  vec4 c = texture(uBack, (pos + shift) / uTexture);
  float grey = dot(c.rgb, vec3(0.2126, 0.7152, 0.0722));
  vec3 g = mix(vec3(grey), c.rgb, 1.7) * 1.05;
  g = mix(g, uSurface, uFill);
  float facing = dot(n, normalize(vec2(-0.62, -0.78)));
  float lobe = 0.1 + 0.9 * pow(max(facing, 0.0), 1.6) + 0.5 * pow(max(-facing, 0.0), 1.6);
  float e = depth / uUnit;
  float line = exp(-(e / 1.05) * (e / 1.05)) + 0.16 * exp(-(e / 5.0) * (e / 5.0));
  g = mix(g, vec3(1.0), clamp(line * lobe, 0.0, 1.0));
  colour = vec4(g, 1.0);
}
