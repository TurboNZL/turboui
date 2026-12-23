package turbo

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.RenderEffect
import androidx.compose.ui.graphics.asComposeRenderEffect
import org.jetbrains.skia.FilterTileMode
import org.jetbrains.skia.ImageFilter
import org.jetbrains.skia.RuntimeEffect
import org.jetbrains.skia.RuntimeShaderBuilder

private val effect by lazy { RuntimeEffect.makeForShader(GLASS) }

actual fun glassEffect(width: Float, height: Float, radius: Float, unit: Float, blur: Float, fill: Float, surface: Color): RenderEffect? {
    val shader = RuntimeShaderBuilder(effect)
    shader.uniform("size", width, height)
    shader.uniform("radius", radius)
    shader.uniform("unit", unit)
    shader.uniform("fill", fill)
    shader.uniform("surface", surface.red, surface.green, surface.blue)
    val soft = ImageFilter.makeBlur(blur, blur, FilterTileMode.CLAMP)
    return ImageFilter.makeRuntimeShader(shader, "content", soft).asComposeRenderEffect()
}
