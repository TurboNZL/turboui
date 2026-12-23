import androidx.compose.ui.ImageComposeScene
import androidx.compose.ui.geometry.Offset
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
        File(png).writeBytes(image.encodeToData(EncodedImageFormat.PNG)!!.bytes)
        scene.close()
        return
    }
    application {
        Window(onCloseRequest = ::exitApplication, title = "turbo-compose", state = rememberWindowState(position = WindowPosition(0.dp, 0.dp), size = DpSize(900.dp, 700.dp))) {
            TurboApp(page, onQuit = ::exitApplication)
        }
    }
}
