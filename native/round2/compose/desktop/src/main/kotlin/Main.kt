@file:OptIn(androidx.compose.ui.ExperimentalComposeUiApi::class)

import androidx.compose.ui.Alignment
import androidx.compose.ui.ImageComposeScene
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.PointerButton
import androidx.compose.ui.input.pointer.PointerButtons
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.input.pointer.PointerType
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Window
import androidx.compose.ui.window.WindowPosition
import androidx.compose.ui.window.application
import androidx.compose.ui.window.rememberWindowState
import org.jetbrains.skia.EncodedImageFormat
import turbo.Page
import turbo.TurboApp
import java.io.File

/** `--png out.png [--look 2] [--menu X,Y]` renders offscreen. */
fun main(args: Array<String>) {
    fun arg(name: String) = args.indexOf(name).takeIf { it >= 0 }?.let { args.getOrNull(it + 1) }
    val page = Page()
    if (arg("--look") == "2") page.expressive = true
    val png = arg("--png")
    if (png != null) {
        arg("--menu")?.split(",")?.let { (x, y) -> page.menu = Offset(x.toFloat(), y.toFloat()) }
        val scene = ImageComposeScene(900, 700, Density(1f)) { TurboApp(page, onQuit = {}, clock = 3f) }
        // the tokens and fonts load in the background
        var image = scene.render()
        repeat(20) { Thread.sleep(50); image = scene.render(it * 16_000_000L) }
        // a real right press and release, through Compose's own event path
        arg("--right-click")?.split(",")?.let { (x, y) ->
            val at = Offset(x.toFloat(), y.toFloat())
            scene.sendPointerEvent(PointerEventType.Press, at, type = PointerType.Mouse, buttons = PointerButtons(isSecondaryPressed = true), button = PointerButton.Secondary)
            scene.sendPointerEvent(PointerEventType.Release, at, type = PointerType.Mouse, buttons = PointerButtons(), button = PointerButton.Secondary)
            image = scene.render(1_000_000_000L)
            println(if (page.menu != null) "menu open" else "menu did not open")
        }
        File(png).writeBytes(image.encodeToData(EncodedImageFormat.PNG)!!.bytes)
        scene.close()
        return
    }
    application {
        // centred, except for the CI script, which clicks at fixed places on a screen the size of the window
        val place = if (System.getenv("TURBO_SHOTS") != null) WindowPosition(0.dp, 0.dp) else WindowPosition(Alignment.Center)
        Window(onCloseRequest = ::exitApplication, title = "turbo-compose", state = rememberWindowState(position = place, size = DpSize(900.dp, 700.dp))) {
            TurboApp(page, onQuit = ::exitApplication)
        }
    }
}
