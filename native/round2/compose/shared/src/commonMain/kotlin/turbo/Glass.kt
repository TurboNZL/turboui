package turbo

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.RenderEffect

/** Our glass as one shader for Skia (desktop) and AGSL (Android), run over the already blurred backdrop. */
const val GLASS = """
uniform shader content;
uniform float2 size;
uniform float radius;
uniform float unit;
uniform float fill;
uniform float3 surface;

half4 main(float2 p) {
    float2 half_ = size * 0.5;
    float2 q = p - half_;
    float2 d = abs(q) - half_ + radius;
    float outside = length(max(d, 0.0)) + min(max(d.x, d.y), 0.0) - radius;
    float2 n = (d.x > 0.0 && d.y > 0.0) ? normalize(d) : (d.x > d.y ? float2(1.0, 0.0) : float2(0.0, 1.0));
    n *= sign(q);
    float depth = -outside;
    float bezel = clamp(min(size.x, size.y) * 0.22, 8.0 * unit, 28.0 * unit);
    float2 shift = float2(0.0);
    if (depth < bezel) { float t = 1.0 - depth / bezel; shift = -n * t * t * bezel * 0.55; }
    half4 c = content.eval(p + shift);
    half grey = dot(c.rgb, half3(0.2126, 0.7152, 0.0722));
    half3 g = mix(half3(grey), c.rgb, 1.7) * 1.05;
    g = mix(g, half3(surface), fill);
    float facing = dot(n, normalize(float2(-0.62, -0.78)));
    float lobe = 0.1 + 0.9 * pow(max(facing, 0.0), 1.6) + 0.5 * pow(max(-facing, 0.0), 1.6);
    float e = depth / unit;
    float line = exp(-(e / 1.05) * (e / 1.05)) + 0.16 * exp(-(e / 5.0) * (e / 5.0));
    g = mix(g, half3(1.0), clamp(line * lobe, 0.0, 1.0));
    return half4(g, 1.0);
}
"""

/** Blur, then [GLASS]. `null` where the platform cannot run a shader here; the panel is then only tinted. */
expect fun glassEffect(width: Float, height: Float, radius: Float, unit: Float, blur: Float, fill: Float, surface: Color): RenderEffect?
