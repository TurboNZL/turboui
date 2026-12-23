@file:OptIn(ExperimentalMaterial3ExpressiveApi::class, ExperimentalMaterial3Api::class)

package turbo

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.focusTarget
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.input.key.*
import androidx.compose.ui.input.pointer.*
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.jetbrains.compose.resources.Font
import turbo.res.*
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.roundToInt
import kotlin.math.sin

/** The moving backdrop, in the coordinates of the whole window. */
private fun DrawScope.backdrop(window: Size, time: Float, p: Palette) {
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
private fun Modifier.glass(page: Page, time: State<Float>, window: IntSize): Modifier {
    val layer = rememberGraphicsLayer()
    var at by remember { mutableStateOf(Offset.Zero) }
    return onGloballyPositioned { at = it.positionInRoot() }.clip(RoundedCornerShape(24.dp)).drawWithContent {
        val p = page.colours
        layer.record(IntSize(size.width.roundToInt(), size.height.roundToInt())) {
            translate(-at.x, -at.y) { backdrop(Size(window.width.toFloat(), window.height.toFloat()), time.value, p) }
        }
        val effect = glassEffect(size.width, size.height, 24.dp.toPx(), 1.dp.toPx(), if (page.clear) 2.dp.toPx() else 7.dp.toPx(), page.fill, p.surface)
        layer.renderEffect = effect
        drawLayer(layer)
        if (effect == null) drawRect(p.surface.copy(alpha = 0.7f))
        drawContent()
    }
}

/** Right-click, or a finger held still, anywhere. Watched before the widgets so they cannot swallow it. */
private fun Modifier.menuGesture(open: (Offset) -> Unit) = pointerInput(Unit) {
    awaitEachGesture {
        // not awaitFirstDown: on the desktop that only ever reports the left mouse button
        var press = awaitPointerEvent(PointerEventPass.Initial)
        while (press.type != PointerEventType.Press) press = awaitPointerEvent(PointerEventPass.Initial)
        val down = press.changes.first()
        val secondary = press.buttons.isSecondaryPressed
        var fire = secondary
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

@Composable
fun TurboApp(page: Page, onQuit: () -> Unit, clock: Float? = null) {
    var tokens by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(Unit) { tokens = Res.readBytes("files/tokens.json").decodeToString() }
    val loaded = tokens ?: return
    if (page.all.isEmpty()) page.all = palettes(loaded)
    Screen(page, onQuit, clock)
}

@Composable
private fun Screen(page: Page, onQuit: () -> Unit, clock: Float?) {
    val p = page.colours
    val m3 = page.expressive
    val time = remember { mutableStateOf(clock ?: 3f) }
    var frameMs by remember { mutableStateOf(0f) }
    if (clock == null) LaunchedEffect(Unit) {
        var start = 0L
        var last = 0L
        while (true) withFrameNanos { now ->
            if (start == 0L) { start = now; last = now }
            time.value = (now - start) / 1e9f
            frameMs = frameMs * 0.95f + (now - last) / 1e6f * 0.05f
            last = now
        }
    }

    val base = if (p.dark) darkColorScheme() else lightColorScheme()
    val soft = if (p.dark) Color.White else Color.Black
    val scheme = base.copy(
        primary = p.accent, onPrimary = p.accentFg, primaryContainer = p.pc, onPrimaryContainer = p.onPc,
        secondaryContainer = if (m3) p.sc else soft.copy(alpha = 0.10f), onSecondaryContainer = if (m3) p.onSc else p.fg,
        surface = p.s1, onSurface = p.fg, onSurfaceVariant = p.fg.copy(alpha = 0.7f),
        surfaceContainer = p.s2, surfaceContainerHigh = p.s3, surfaceContainerHighest = if (m3) p.s3 else soft.copy(alpha = 0.10f),
        outline = soft.copy(alpha = 0.2f),
    )
    val family = if (m3) FontFamily(Font(Res.font.roboto_regular), Font(Res.font.roboto_bold, FontWeight.Bold))
    else FontFamily(Font(Res.font.inter_regular), Font(Res.font.inter_semibold, FontWeight.Bold))
    val t = Typography()
    val type = t.copy(
        headlineSmall = t.headlineSmall.copy(fontFamily = family, fontWeight = FontWeight.Bold),
        bodyLarge = t.bodyLarge.copy(fontFamily = family, fontSize = 15.sp),
        bodyMedium = t.bodyMedium.copy(fontFamily = family, fontSize = 15.sp),
        labelLarge = t.labelLarge.copy(fontFamily = family),
        bodySmall = t.bodySmall.copy(fontFamily = family),
    )
    val focus = remember { FocusRequester() }
    var window by remember { mutableStateOf(IntSize.Zero) }

    MaterialExpressiveTheme(colorScheme = scheme, motionScheme = MotionScheme.expressive(), typography = type) {
        CompositionLocalProvider(LocalContentColor provides p.fg) {
            Box(
                Modifier.fillMaxSize().onSizeChanged { window = it }.focusRequester(focus).focusTarget()
                    .onPreviewKeyEvent { e ->
                        if (e.type != KeyEventType.KeyDown) false
                        else if (e.key == Key.Escape && page.menu != null) { page.menu = null; true }
                        else if (!page.typing && e.key == Key.One) { page.expressive = false; true }
                        else if (!page.typing && e.key == Key.Two) { page.expressive = true; true }
                        else false
                    }
                    .menuGesture { page.menu = it },
            ) {
                LaunchedEffect(Unit) { focus.requestFocus() }
                Canvas(Modifier.fillMaxSize()) { backdrop(size, time.value, p) }
                val card = Modifier.align(Alignment.TopCenter).safeDrawingPadding().padding(horizontal = 8.dp, vertical = 16.dp).widthIn(max = 440.dp).fillMaxSize()
                val body: @Composable () -> Unit = { Card(page, time) }
                if (m3) Box(card.clip(RoundedCornerShape(32.dp)).background(p.s1)) { body() }
                else Box(card.glass(page, time, window)) { body() }
                if (clock == null) Text("${(frameMs * 10).roundToInt() / 10f} ms", Modifier.align(Alignment.BottomStart).padding(8.dp), fontSize = 11.sp)
                Menu(page, time, window, onQuit)
            }
        }
    }
}

@Composable
private fun Card(page: Page, time: State<Float>) {
    val p = page.colours
    val m3 = page.expressive
    Column(Modifier.padding(20.dp).fillMaxSize(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text("Turbo native test", style = MaterialTheme.typography.headlineSmall)
        // M3 Expressive's connected button group
        Row(horizontalArrangement = Arrangement.spacedBy(ButtonGroupDefaults.ConnectedSpaceBetween)) {
            listOf("Our glass", "M3 Expressive").forEachIndexed { i, name ->
                ToggleButton(
                    checked = page.expressive == (i == 1),
                    onCheckedChange = { page.expressive = i == 1 },
                    modifier = Modifier.weight(1f),
                    shapes = if (i == 0) ButtonGroupDefaults.connectedLeadingButtonShapes() else ButtonGroupDefaults.connectedTrailingButtonShapes(),
                    colors = ToggleButtonDefaults.colors(containerColor = MaterialTheme.colorScheme.secondaryContainer, contentColor = MaterialTheme.colorScheme.onSecondaryContainer),
                ) { Text(name, maxLines = 1) }
            }
        }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(onClick = { page.clicks++ }, shapes = ButtonDefaults.shapes()) { Text("Click me") }
            Text("Clicked ${page.clicks} times", Modifier.weight(1f))
            FilledTonalButton(onClick = { page.toggleMode() }, shapes = ButtonDefaults.shapes()) { Text(if (p.dark) "Light" else "Dark") }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            for ((name, clear) in listOf("Real glass" to false, "Clear glass" to true)) {
                ToggleButton(checked = page.clear == clear, onCheckedChange = { page.clear = clear }, enabled = !m3) { Text(name) }
            }
        }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Slider(value = page.tint ?: page.fill, onValueChange = { page.tint = it }, valueRange = 0f..0.9f, modifier = Modifier.weight(1f))
            Text("Tint")
        }
        Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            page.all.forEachIndexed { i, q ->
                if (q.dark == p.dark) {
                    val ring = if (i == page.palette) p.fg else Color.Transparent
                    Box(Modifier.size(26.dp).border(2.dp, ring, CircleShape).padding(3.dp).clip(CircleShape).background(q.accent).clickable { page.choose(i) })
                }
            }
        }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            TextField(
                value = page.draft, onValueChange = { page.draft = it }, singleLine = true,
                placeholder = { Text("New server name") }, shape = RoundedCornerShape(16.dp),
                colors = TextFieldDefaults.colors(focusedIndicatorColor = Color.Transparent, unfocusedIndicatorColor = Color.Transparent),
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done), keyboardActions = KeyboardActions(onDone = { page.add() }),
                modifier = Modifier.weight(1f).onFocusChanged { page.typing = it.isFocused }
                    .onPreviewKeyEvent { if (it.key == Key.Enter && it.type == KeyEventType.KeyDown) { page.add(); true } else false },
            )
            Button(onClick = { page.add() }, shapes = ButtonDefaults.shapes()) { Text("Add") }
        }
        LazyColumn(Modifier.weight(1f).fillMaxWidth()) {
            items(page.rows.size) { i ->
                val on = i == page.selected
                val fill = if (!on) Color.Transparent else if (m3) p.pc else p.accent
                val ink = if (!on) p.fg else if (m3) p.onPc else p.accentFg
                Box(
                    Modifier.fillMaxWidth().height(44.dp).padding(vertical = 2.dp).clip(RoundedCornerShape(20.dp)).background(fill)
                        .clickable { page.selected = i }.padding(start = 16.dp),
                    contentAlignment = Alignment.CenterStart,
                ) { Text(page.rows[i], color = ink, maxLines = 1) }
            }
        }
    }
}

/** At the pointer: a tonal sheet in M3 Expressive, a pane of glass otherwise; the items are Material's either way. */
@Composable
private fun BoxScope.Menu(page: Page, time: State<Float>, window: IntSize, onQuit: () -> Unit) {
    val at = page.menu ?: return
    var size by remember { mutableStateOf(IntSize.Zero) }
    // a click anywhere else closes it
    Box(Modifier.matchParentSize().pointerInput(Unit) { awaitEachGesture { awaitFirstDown(); page.menu = null } })
    val place = Modifier.offset {
        IntOffset(at.x.roundToInt().coerceIn(0, (window.width - size.width).coerceAtLeast(0)), at.y.roundToInt().coerceIn(0, (window.height - size.height).coerceAtLeast(0)))
    }.onSizeChanged { size = it }.width(220.dp)
    val surface = if (page.expressive) place.clip(RoundedCornerShape(24.dp)).background(page.colours.s3) else place.glass(page, time, window)
    Column(surface.padding(8.dp)) {
        MENU.forEachIndexed { i, name -> DropdownMenuItem(text = { Text(name) }, onClick = { page.pick(i, onQuit) }) }
    }
}
