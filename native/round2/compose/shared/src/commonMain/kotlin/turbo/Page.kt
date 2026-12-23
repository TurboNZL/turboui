package turbo

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive

val MENU = listOf("Next look", "Next colour", "Light / dark", "Clear / real glass", "Reset", "Quit")

data class Palette(
    val id: String, val dark: Boolean, val bg: Color, val surface: Color, val fg: Color, val accent: Color, val accentFg: Color,
    // M3 Expressive's tonal roles
    val pc: Color, val onPc: Color, val sc: Color, val onSc: Color, val s1: Color, val s2: Color, val s3: Color,
)

private fun hex(s: String) = Color(0xFF000000 or s.removePrefix("#").toLong(16))

fun palettes(tokens: String): List<Palette> = Json.parseToJsonElement(tokens).jsonObject["palettes"]!!.jsonArray.map { entry ->
    val p = entry.jsonObject
    val m = p["m3e"]!!.jsonObject
    fun c(key: String) = hex(p[key]!!.jsonPrimitive.content)
    fun t(key: String) = hex(m[key]!!.jsonPrimitive.content)
    Palette(
        p["id"]!!.jsonPrimitive.content, p["mode"]!!.jsonPrimitive.content == "dark", c("bg"), c("surface"), c("fg"), c("accent"), c("accent_fg"),
        t("pc"), t("on_pc"), t("sc"), t("on_sc"), t("s1"), t("s2"), t("s3"),
    )
}

private val named = listOf("Servers", "Backups", "Mods and plugins", "Network")
private fun firstRows() = List(1000) { named.getOrNull(it) ?: "Server ${it + 1}" }

/** Everything on the page that can change. */
class Page {
    var all: List<Palette> = emptyList()
    var palette by mutableStateOf(0)
    var expressive by mutableStateOf(false)
    var clear by mutableStateOf(false)
    var tint by mutableStateOf<Float?>(null)
    var clicks by mutableStateOf(0)
    var draft by mutableStateOf("")
    var typing by mutableStateOf(false)
    var selected by mutableStateOf(0)
    val rows = mutableStateListOf<String>().apply { addAll(firstRows()) }
    var menu by mutableStateOf<Offset?>(null)

    val colours get() = all[palette]
    val fill get() = if (clear) 0.05f else tint ?: if (colours.dark) 0.34f else 0.46f

    fun choose(i: Int) { palette = i; tint = null }

    private fun nextColour() = choose((1..all.size).map { (palette + it) % all.size }.first { all[it].dark == colours.dark })

    fun toggleMode() {
        val id = colours.id
        val twin = if (id.endsWith("-light")) id.removeSuffix("-light") else "$id-light"
        all.indexOfFirst { it.id == twin }.takeIf { it >= 0 }?.let { choose(it) }
    }

    fun add() {
        val name = draft.trim()
        if (name.isEmpty()) return
        rows.add(0, name)
        selected = 0
        draft = ""
    }

    fun pick(item: Int, onQuit: () -> Unit) {
        menu = null
        when (item) {
            0 -> expressive = !expressive
            1 -> nextColour()
            2 -> toggleMode()
            3 -> clear = !clear
            4 -> { palette = 0; clear = false; tint = null; clicks = 0; draft = ""; selected = 0; rows.clear(); rows.addAll(firstRows()) }
            else -> onQuit()
        }
    }
}
