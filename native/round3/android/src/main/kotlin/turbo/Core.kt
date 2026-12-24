package turbo

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import org.json.JSONObject

/** The Rust core (`round3/core`), reached through `round3/jni`. */
object Core {
    init { System.loadLibrary("turbo_app_jni") }

    @JvmStatic external fun act(code: Int, i: Int, x: Float, y: Float, text: String)
    @JvmStatic external fun snapshot(): String
    @JvmStatic external fun row(i: Int): String
    @JvmStatic external fun motion(): FloatArray
}

/** The numbers `Action::decode` knows. */
object Act {
    const val LOOK = 0
    const val CLICK = 1
    const val MODE = 2
    const val CLEAR = 3
    const val TINT = 4
    const val COLOUR = 5
    const val ADD = 6
    const val SELECT = 7
    const val OPEN_MENU = 8
    const val CLOSE_MENU = 9
    const val PICK = 10
    const val PRESS = 11
    const val STARTED = 12
}

/** Places in the `Motion` array. */
object Moving {
    const val CARD_ALPHA = 0
    const val CARD_SCALE = 1
    const val CARD_RISE = 2
    const val MENU_ALPHA = 3
    const val MENU_SCALE = 4
    const val ROW_MARK = 5
    const val RING = 6
    const val PRESS = 7
}

/** What Compose watches: the last snapshot, and this frame's motion. */
class Bridge {
    var s by mutableStateOf(JSONObject(Core.snapshot()))
        private set
    var m by mutableStateOf(Core.motion())
        private set

    fun send(code: Int, i: Int = 0, x: Float = 0f, y: Float = 0f, text: String = "") {
        Core.act(code, i, x, y, text)
        s = JSONObject(Core.snapshot())
    }

    fun frame() {
        m = Core.motion()
        // the core drops a closed menu once it has faded
        val menu = s.optJSONObject("menu")
        if (menu != null && !menu.getBoolean("open") && m[Moving.MENU_ALPHA] == 0f) s = JSONObject(Core.snapshot())
    }
}
