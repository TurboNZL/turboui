@file:OptIn(ExperimentalMaterial3ExpressiveApi::class, ExperimentalMaterial3Api::class)

package turbo

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.*
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.json.JSONObject
import kotlin.math.roundToInt

/** The Compose painter: shows the core's snapshot with Material's widgets and sends back what was done. No rules live here. */

/** The colours of one snapshot. */
class Colours(s: JSONObject) {
    private val c = s.getJSONObject("colours")
    private fun of(name: String) = Color(c.getLong(name).toInt())
    val dark = s.getBoolean("dark")
    val bg = of("bg")
    val surface = of("surface")
    val fg = of("fg")
    val accent = of("accent")
    val accentInk = of("accent_ink")
    val tonal = of("tonal")
    val tonalInk = of("tonal_ink")
    val card = of("card")
    val sheet = of("sheet")
    val mark = of("mark")
    val markInk = of("mark_ink")
    val track = of("track")
}

private fun JSONObject.word(list: String, i: Int) = getJSONArray(list).getString(i)

/** Right-click, or a finger held still, anywhere. Watched before the widgets so they cannot swallow it. */
private fun Modifier.menuGesture(open: (Offset) -> Unit) = pointerInput(Unit) {
    awaitEachGesture {
        var press = awaitPointerEvent(PointerEventPass.Initial)
        while (press.type != PointerEventType.Press) press = awaitPointerEvent(PointerEventPass.Initial)
        val down = press.changes.first()
        var fire = press.buttons.isSecondaryPressed
        if (!fire && down.type == PointerType.Touch) {
            fire = withTimeoutOrNull(500) {
                while (true) {
                    val c = awaitPointerEvent(PointerEventPass.Initial).changes.first()
                    if (!c.pressed || (c.position - down.position).getDistance() > viewConfiguration.touchSlop) break
                }
                false
            } ?: true
        }
        if (fire) {
            open(down.position)
            down.consume()
            do {
                val e = awaitPointerEvent(PointerEventPass.Initial)
                e.changes.forEach { it.consume() }
            } while (e.changes.any { it.pressed })
        }
    }
}

/** Tells the core when button [id] is held, and takes its squeeze. */
@Composable
private fun squeeze(app: Bridge, id: Int): Pair<Modifier, MutableInteractionSource> {
    val source = remember { MutableInteractionSource() }
    val down by source.collectIsPressedAsState()
    LaunchedEffect(down) { app.send(Act.PRESS, id, x = if (down) 1f else 0f) }
    return Modifier.graphicsLayer {
        scaleX = app.m[Moving.PRESS + id]
        scaleY = app.m[Moving.PRESS + id]
    } to source
}

/** One of the buttons the core knows: lit when [on], Material's shapes either way. */
@Composable
private fun Press(app: Bridge, id: Int, label: String, on: Boolean, modifier: Modifier = Modifier, enabled: Boolean = true, click: () -> Unit) {
    val p = Colours(app.s)
    val (moving, source) = squeeze(app, id)
    Button(
        onClick = click, modifier = modifier.then(moving), enabled = enabled, shapes = ButtonDefaults.shapes(), interactionSource = source,
        colors = ButtonDefaults.buttonColors(containerColor = if (on) p.accent else p.tonal, contentColor = if (on) p.accentInk else p.tonalInk),
    ) { Text(label, maxLines = 1) }
}

@Composable
fun Painter(app: Bridge) {
    val s = app.s
    val p = Colours(s)
    val m3 = s.getBoolean("expressive")
    val time = remember { mutableStateOf(3f) }
    LaunchedEffect(Unit) {
        var start = 0L
        while (true) withFrameNanos { now ->
            if (start == 0L) start = now
            time.value = (now - start) / 1e9f
        }
    }

    val assets = LocalContext.current.assets
    val (inter, roboto) = remember {
        FontFamily(Font("Inter-Regular.ttf", assets), Font("Inter-SemiBold.ttf", assets, FontWeight.Bold)) to
            FontFamily(Font("Roboto-Regular.ttf", assets), Font("Roboto-Bold.ttf", assets, FontWeight.Bold))
    }
    val family = if (m3) roboto else inter
    val t = Typography()
    val type = t.copy(
        headlineSmall = t.headlineSmall.copy(fontFamily = family, fontWeight = FontWeight.Bold),
        bodyLarge = t.bodyLarge.copy(fontFamily = family, fontSize = 15.sp),
        bodyMedium = t.bodyMedium.copy(fontFamily = family, fontSize = 15.sp),
        labelLarge = t.labelLarge.copy(fontFamily = family),
        bodySmall = t.bodySmall.copy(fontFamily = family),
    )
    val scheme = (if (p.dark) darkColorScheme() else lightColorScheme()).copy(
        primary = p.accent, onPrimary = p.accentInk, secondaryContainer = p.tonal, onSecondaryContainer = p.tonalInk,
        surface = p.card, onSurface = p.fg, onSurfaceVariant = p.fg.copy(alpha = 0.7f),
        surfaceContainerHighest = p.tonal, outline = p.track,
    )
    var window by remember { mutableStateOf(IntSize.Zero) }

    MaterialExpressiveTheme(colorScheme = scheme, motionScheme = MotionScheme.expressive(), typography = type) {
        CompositionLocalProvider(LocalContentColor provides p.fg) {
            Box(Modifier.fillMaxSize().onSizeChanged { window = it }.menuGesture { app.send(Act.OPEN_MENU, x = it.x, y = it.y) }) {
                Canvas(Modifier.fillMaxSize()) { backdrop(size, time.value, p) }
                val card = Modifier.align(Alignment.TopCenter).safeDrawingPadding().padding(horizontal = 8.dp, vertical = 16.dp).widthIn(max = 440.dp).fillMaxSize()
                    .graphicsLayer {
                        alpha = app.m[Moving.CARD_ALPHA]
                        scaleX = app.m[Moving.CARD_SCALE]
                        scaleY = app.m[Moving.CARD_SCALE]
                        translationY = app.m[Moving.CARD_RISE].dp.toPx()
                    }
                if (m3) Box(card.clip(RoundedCornerShape(32.dp)).background(p.card)) { Card(app) }
                else Box(card.glass(app, time, window)) { Card(app) }
                Menu(app, time, window)
            }
        }
    }
}

@Composable
private fun Card(app: Bridge) {
    val s = app.s
    val p = Colours(s)
    var draft by remember { mutableStateOf("") }
    val add = {
        app.send(Act.ADD, text = draft)
        draft = ""
    }
    Column(Modifier.padding(20.dp).fillMaxSize(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(s.getString("title"), style = MaterialTheme.typography.headlineSmall)
        Row(horizontalArrangement = Arrangement.spacedBy(2.dp)) {
            for (i in 0..1) Press(app, i, s.word("looks", i), s.getBoolean("expressive") == (i == 1), Modifier.weight(1f)) { app.send(Act.LOOK, i) }
        }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Press(app, 2, s.getString("click"), true) { app.send(Act.CLICK) }
            Text(s.getString("count"), Modifier.weight(1f))
            Press(app, 3, s.getString("mode"), false) { app.send(Act.MODE) }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            for (i in 0..1) Press(app, 4 + i, s.word("glass_choices", i), s.getBoolean("clear") == (i == 1), enabled = s.getBoolean("glass_choice_enabled")) { app.send(Act.CLEAR, i) }
        }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Slider(value = s.getDouble("fill").toFloat(), onValueChange = { app.send(Act.TINT, x = it) }, valueRange = 0f..0.9f, modifier = Modifier.weight(1f))
            Text(s.getString("tint"))
        }
        val swatches = s.getJSONArray("swatches")
        Row(
            Modifier.horizontalScroll(rememberScrollState()).drawWithContent {
                drawContent()
                val step = 34.dp.toPx()
                drawCircle(p.fg, 12.dp.toPx(), Offset(13.dp.toPx() + app.m[Moving.RING] * step, size.height / 2), style = Stroke(2.dp.toPx()))
            },
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            for (i in 0 until swatches.length()) {
                val q = swatches.getJSONObject(i)
                Box(Modifier.size(26.dp).padding(3.dp).clip(CircleShape).background(Color(q.getLong("colour").toInt())).clickable { app.send(Act.COLOUR, q.getInt("id")) })
            }
        }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            TextField(
                value = draft, onValueChange = { draft = it }, singleLine = true,
                placeholder = { Text(s.getString("hint")) }, shape = RoundedCornerShape(16.dp),
                colors = TextFieldDefaults.colors(focusedIndicatorColor = Color.Transparent, unfocusedIndicatorColor = Color.Transparent),
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done), keyboardActions = KeyboardActions(onDone = { add() }),
                modifier = Modifier.weight(1f),
            )
            Press(app, 6, s.getString("add"), true) { add() }
        }
        Rows(app, Modifier.weight(1f).fillMaxWidth())
    }
}

/** The long list, with the core's highlight sliding under the words. */
@Composable
private fun Rows(app: Bridge, modifier: Modifier) {
    val s = app.s
    val p = Colours(s)
    val list = rememberLazyListState()
    val selected = s.getInt("selected")
    val version = s.getInt("rows_version")
    LaunchedEffect(version) { list.scrollToItem(0) }
    LazyColumn(
        modifier.clipToBounds().drawBehind {
            val row = 44.dp.roundToPx()
            val y = (app.m[Moving.ROW_MARK] - list.firstVisibleItemIndex) * row - list.firstVisibleItemScrollOffset
            drawRoundRect(p.mark, Offset(0f, y + 2.dp.toPx()), Size(size.width, 40.dp.toPx()), CornerRadius(20.dp.toPx()))
        },
        state = list,
    ) {
        items(s.getInt("rows")) { i ->
            Box(
                Modifier.fillMaxWidth().height(44.dp).padding(vertical = 2.dp).clip(RoundedCornerShape(20.dp))
                    .clickable { app.send(Act.SELECT, i) }.padding(start = 16.dp),
                contentAlignment = Alignment.CenterStart,
            ) { Text(remember(i, version) { Core.row(i) }, color = if (i == selected) p.markInk else p.fg, maxLines = 1) }
        }
    }
}

/** At the finger: a tonal sheet in M3 Expressive, a pane of glass otherwise. It grows and fades as the core says. */
@Composable
private fun BoxScope.Menu(app: Bridge, time: State<Float>, window: IntSize) {
    val s = app.s
    val menu = s.optJSONObject("menu") ?: return
    val open = menu.getBoolean("open")
    val at = Offset(menu.getDouble("x").toFloat(), menu.getDouble("y").toFloat())
    var size by remember { mutableStateOf(IntSize.Zero) }
    // a touch anywhere else closes it
    if (open) Box(Modifier.matchParentSize().pointerInput(Unit) { awaitEachGesture { awaitFirstDown(); app.send(Act.CLOSE_MENU) } })
    fun corner() = IntOffset(at.x.roundToInt().coerceIn(0, (window.width - size.width).coerceAtLeast(0)), at.y.roundToInt().coerceIn(0, (window.height - size.height).coerceAtLeast(0)))
    val place = Modifier.offset { corner() }.onSizeChanged { size = it }.width(220.dp).graphicsLayer {
        alpha = app.m[Moving.MENU_ALPHA]
        scaleX = app.m[Moving.MENU_SCALE]
        scaleY = app.m[Moving.MENU_SCALE]
        // it grows out of the point nearest the finger
        val c = corner()
        if (size.width > 0 && size.height > 0) transformOrigin = TransformOrigin(((at.x - c.x) / size.width).coerceIn(0f, 1f), ((at.y - c.y) / size.height).coerceIn(0f, 1f))
    }
    val surface = if (s.getBoolean("expressive")) place.clip(RoundedCornerShape(24.dp)).background(Colours(s).sheet) else place.glass(app, time, window)
    Column(surface.padding(8.dp)) {
        for (i in 0..5) DropdownMenuItem(text = { Text(s.word("menu_items", i)) }, onClick = { if (open) app.send(Act.PICK, i) })
    }
}
