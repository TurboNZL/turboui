package turbo

import android.graphics.RuntimeShader
import android.graphics.Shader
import android.os.Build
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.RenderEffect
import androidx.compose.ui.graphics.asComposeRenderEffect
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import kotlin.math.cos
import kotlin.math.roundToInt
import kotlin.math.sin

/** Our glass as one shader in AGSL, run over the already blurred backdrop. */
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


/** Blur, then [GLASS]. `null` before Android 13; the panel is then only tinted. */
private fun glassEffect(width: Float, height: Float, radius: Float, unit: Float, blur: Float, fill: Float, surface: Color): RenderEffect? {
    // runtime shaders arrived in Android 13
    if (Build.VERSION.SDK_INT < 33) return null
    val shader = RuntimeShader(GLASS)
    shader.setFloatUniform("size", width, height)
    shader.setFloatUniform("radius", radius)
    shader.setFloatUniform("unit", unit)
    shader.setFloatUniform("fill", fill)
    shader.setFloatUniform("surface", surface.red, surface.green, surface.blue)
    val soft = android.graphics.RenderEffect.createBlurEffect(blur, blur, Shader.TileMode.CLAMP)
    val glass = android.graphics.RenderEffect.createRuntimeShaderEffect(shader, "content")
    return android.graphics.RenderEffect.createChainEffect(glass, soft).asComposeRenderEffect()
}

/** The moving backdrop, in the coordinates of the whole window. */
fun DrawScope.backdrop(window: Size, time: Float, p: Colours) {
    val w = window.width
    val h = window.height
    val t = time * 0.25f
    drawRect(p.bg, size = window)
    val a = p.accent
    fun blob(c: Color, x: Float, y: Float, r: Float) {
        for (i in 0..5) drawCircle(c.copy(alpha = if (i == 5) 1f else 0.16f), r * h * (1f - i * 0.035f), Offset(x * w, y * h))
    }
    blob(a, 0.28f + 0.14f * sin(t), 0.34f + 0.12f * cos(t * 1.3f), 0.24f)
    blob(Color(a.green, a.blue, a.red), 0.72f + 0.10f * cos(t * 0.8f), 0.66f + 0.16f * sin(t * 1.1f), 0.29f)
    blob(Color(a.blue, a.red, a.green), 0.55f + 0.25f * sin(t * 0.6f), 0.14f, 0.13f)
    val stripe = Color(1f - p.bg.red, 1f - p.bg.green, 1f - p.bg.blue, 0.22f)
    val step = h / 9f
    var x = 0f
    while (x < w + h * 0.6f) {
        drawLine(stripe, Offset(x, 0f), Offset(x - h * 0.6f, h), strokeWidth = step * 0.05f)
        x += step
    }
}


/** A panel of our glass: the backdrop drawn again behind it, blurred and bent. */
@Composable
fun Modifier.glass(app: Bridge, time: State<Float>, window: IntSize): Modifier {
    val layer = rememberGraphicsLayer()
    var at by remember { mutableStateOf(Offset.Zero) }
    return onGloballyPositioned { at = it.positionInRoot() }.clip(RoundedCornerShape(24.dp)).drawWithContent {
        val p = Colours(app.s)
        layer.record(IntSize(size.width.roundToInt(), size.height.roundToInt())) {
            translate(-at.x, -at.y) { backdrop(Size(window.width.toFloat(), window.height.toFloat()), time.value, p) }
        }
        val effect = glassEffect(size.width, size.height, 24.dp.toPx(), 1.dp.toPx(), (app.s.getDouble("blur") / 2).toFloat().dp.toPx(), app.s.getDouble("fill").toFloat(), p.surface)
        layer.renderEffect = effect
        drawLayer(layer)
        if (effect == null) drawRect(p.surface.copy(alpha = 0.7f))
        drawContent()
    }
}
