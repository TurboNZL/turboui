package turbo

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.withFrameNanos

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            val app = remember { Bridge().apply { send(Act.STARTED) } }
            LaunchedEffect(Unit) { while (true) withFrameNanos { app.frame() } }
            BackHandler(app.s.optJSONObject("menu")?.optBoolean("open") == true) { app.send(Act.CLOSE_MENU) }
            LaunchedEffect(app.s.getBoolean("quit")) { if (app.s.getBoolean("quit")) finish() }
            Painter(app)
        }
    }
}
