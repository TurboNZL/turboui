package turbo

import android.graphics.RuntimeShader
import android.graphics.Shader
import android.os.Build
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.RenderEffect
import androidx.compose.ui.graphics.asComposeRenderEffect

actual fun glassEffect(width: Float, height: Float, radius: Float, unit: Float, blur: Float, fill: Float, surface: Color): RenderEffect? {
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
