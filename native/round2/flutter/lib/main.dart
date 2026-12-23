// turbo-flutter: the page of SPEC.md with Flutter's own widgets (Material 3; its library has no Expressive components).
import 'dart:convert';
import 'dart:io' show Platform, exit;
import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/gestures.dart';
import 'package:flutter/scheduler.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

const menuItems = ['Next look', 'Next colour', 'Light / dark', 'Clear / real glass', 'Reset', 'Quit'];
const named = ['Servers', 'Backups', 'Mods and plugins', 'Network'];

class Palette {
  Palette(Map<String, dynamic> p)
      : id = p['id'],
        dark = p['mode'] == 'dark',
        bg = hex(p['bg']),
        surface = hex(p['surface']),
        fg = hex(p['fg']),
        accent = hex(p['accent']),
        accentFg = hex(p['accent_fg']),
        pc = hex(p['m3e']['pc']),
        onPc = hex(p['m3e']['on_pc']),
        sc = hex(p['m3e']['sc']),
        onSc = hex(p['m3e']['on_sc']),
        s1 = hex(p['m3e']['s1']),
        s2 = hex(p['m3e']['s2']),
        s3 = hex(p['m3e']['s3']);
  final String id;
  final bool dark;
  final Color bg, surface, fg, accent, accentFg, pc, onPc, sc, onSc, s1, s2, s3;
}

Color hex(String s) => Color(0xff000000 | int.parse(s.substring(1), radix: 16));

List<Palette> parsePalettes(String tokens) => [for (final p in jsonDecode(tokens)['palettes']) Palette(p)];

List<String> firstRows() => List.generate(1000, (i) => i < named.length ? named[i] : 'Server ${i + 1}');

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  final palettes = parsePalettes(await rootBundle.loadString('assets/tokens.json'));
  ui.FragmentProgram? glass;
  if (ui.ImageFilter.isShaderFilterSupported) glass = await ui.FragmentProgram.fromAsset('shaders/glass.frag');
  runApp(TurboApp(palettes: palettes, glass: glass));
}

class TurboApp extends StatefulWidget {
  const TurboApp({super.key, required this.palettes, this.glass, this.clock, this.expressive = false, this.menuAt});
  final List<Palette> palettes;
  final ui.FragmentProgram? glass;

  /// set for pictures: a fixed moment instead of a running clock
  final double? clock;
  final bool expressive;
  final Offset? menuAt;

  @override
  State<TurboApp> createState() => _TurboAppState();
}

class _TurboAppState extends State<TurboApp> with SingleTickerProviderStateMixin {
  late bool expressive = widget.expressive;
  late Offset? menu = widget.menuAt;
  int palette = 0;
  bool clear = false;
  double? tint;
  int clicks = 0;
  int selected = 0;
  List<String> rows = firstRows();
  final draft = TextEditingController();
  final typing = FocusNode();
  late final time = ValueNotifier<double>(widget.clock ?? 3);
  final frameMs = ValueNotifier<double>(0);
  Ticker? ticker;

  @override
  void initState() {
    super.initState();
    if (widget.clock == null) {
      var last = Duration.zero;
      ticker = createTicker((now) {
        time.value = now.inMicroseconds / 1e6;
        frameMs.value = frameMs.value * 0.95 + (now - last).inMicroseconds / 1000 * 0.05;
        last = now;
      })..start();
    }
    HardwareKeyboard.instance.addHandler(key);
  }

  @override
  void dispose() {
    HardwareKeyboard.instance.removeHandler(key);
    ticker?.dispose();
    draft.dispose();
    typing.dispose();
    super.dispose();
  }

  bool key(KeyEvent e) {
    if (e is! KeyDownEvent) return false;
    if (e.logicalKey == LogicalKeyboardKey.escape && menu != null) {
      setState(() => menu = null);
      return true;
    }
    if (!typing.hasFocus && (e.character == '1' || e.character == '2')) {
      setState(() => expressive = e.character == '2');
      return true;
    }
    return false;
  }

  Palette get p => widget.palettes[palette];
  double get fill => clear ? 0.05 : tint ?? (p.dark ? 0.34 : 0.46);

  void choose(int i) => setState(() {
        palette = i;
        tint = null;
      });

  void nextColour() {
    final n = widget.palettes.length;
    choose(List.generate(n, (i) => (palette + i + 1) % n).firstWhere((i) => widget.palettes[i].dark == p.dark));
  }

  void toggleMode() {
    final twin = p.id.endsWith('-light') ? p.id.substring(0, p.id.length - 6) : '${p.id}-light';
    final i = widget.palettes.indexWhere((q) => q.id == twin);
    if (i >= 0) choose(i);
  }

  void add() {
    final name = draft.text.trim();
    if (name.isEmpty) return;
    setState(() {
      rows.insert(0, name);
      selected = 0;
      draft.clear();
    });
  }

  void pick(int item) {
    setState(() => menu = null);
    switch (item) {
      case 0:
        setState(() => expressive = !expressive);
      case 1:
        nextColour();
      case 2:
        toggleMode();
      case 3:
        setState(() => clear = !clear);
      case 4:
        setState(() {
          palette = clicks = selected = 0;
          clear = false;
          tint = null;
          rows = firstRows();
          draft.clear();
        });
      default:
        // on the desktop there is no navigator to pop out of
        if (Platform.isAndroid) {
          SystemNavigator.pop();
        } else {
          exit(0);
        }
    }
  }

  ThemeData theme() {
    final m3 = expressive;
    final soft = p.dark ? Colors.white : Colors.black;
    final base = p.dark ? const ColorScheme.dark() : const ColorScheme.light();
    final scheme = base.copyWith(
      primary: p.accent,
      onPrimary: p.accentFg,
      primaryContainer: p.pc,
      onPrimaryContainer: p.onPc,
      secondaryContainer: m3 ? p.sc : soft.withValues(alpha: 0.10),
      onSecondaryContainer: m3 ? p.onSc : p.fg,
      surface: p.s1,
      onSurface: p.fg,
      surfaceContainer: p.s2,
      surfaceContainerHighest: m3 ? p.s3 : soft.withValues(alpha: 0.10),
      outline: soft.withValues(alpha: 0.2),
    );
    return ThemeData(useMaterial3: true, colorScheme: scheme, fontFamily: m3 ? 'Roboto' : 'Inter', visualDensity: VisualDensity.standard);
  }

  @override
  Widget build(BuildContext context) => MaterialApp(debugShowCheckedModeBanner: false, title: 'turbo-flutter', theme: theme(), home: Builder(builder: page));

  Widget page(BuildContext context) {
    final card = Padding(padding: const EdgeInsets.all(20), child: body(context));
    return Scaffold(
      backgroundColor: p.bg,
      body: Listener(
        onPointerDown: (e) {
          if (e.buttons == kSecondaryMouseButton) setState(() => menu = e.position);
        },
        child: GestureDetector(
          behavior: HitTestBehavior.translucent,
          onLongPressStart: (e) => setState(() => menu = e.globalPosition),
          child: Stack(children: [
            Positioned.fill(child: CustomPaint(painter: Backdrop(time, p))),
            SafeArea(
              child: Align(
                alignment: Alignment.topCenter,
                child: Padding(
                  padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 16),
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(maxWidth: 440),
                    child: SizedBox.expand(
                      child: expressive
                          ? Material(color: p.s1, borderRadius: BorderRadius.circular(32), clipBehavior: Clip.antiAlias, child: card)
                          : Glass(program: widget.glass, fill: fill, blur: clear ? 2 : 7, surface: p.surface, child: card),
                    ),
                  ),
                ),
              ),
            ),
            if (widget.clock == null)
              Positioned(left: 8, bottom: 6, child: ValueListenableBuilder(valueListenable: frameMs, builder: (_, v, _) => Text('${v.toStringAsFixed(1)} ms', style: TextStyle(fontSize: 11, color: p.fg)))),
            if (menu != null) ...menuLayer(context),
          ]),
        ),
      ),
    );
  }

  List<Widget> menuLayer(BuildContext context) {
    final screen = MediaQuery.sizeOf(context);
    const w = 220.0, h = 6 * 48.0 + 16;
    final left = math.max(0.0, math.min(menu!.dx, screen.width - w - 8));
    final top = math.max(0.0, math.min(menu!.dy, screen.height - h - 8));
    final items = Padding(
      padding: const EdgeInsets.all(8),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        for (final (i, name) in menuItems.indexed) MenuItemButton(onPressed: () => pick(i), child: Text(name)),
      ]),
    );
    return [
      // a tap anywhere else closes it
      Positioned.fill(child: GestureDetector(behavior: HitTestBehavior.opaque, onTap: () => setState(() => menu = null))),
      Positioned(
        left: left,
        top: top,
        width: w,
        height: h,
        child: expressive
            ? Material(color: p.s3, borderRadius: BorderRadius.circular(24), child: items)
            : Glass(program: widget.glass, fill: math.min(fill + 0.2, 0.9), blur: 7, surface: p.surface, child: items),
      ),
    ];
  }

  Widget body(BuildContext context) {
    final m3 = expressive;
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, spacing: 8, children: [
      Text('Turbo native test', style: TextStyle(fontSize: 24, fontWeight: m3 ? FontWeight.w700 : FontWeight.w600)),
      SegmentedButton<bool>(
        showSelectedIcon: false,
        style: SegmentedButton.styleFrom(selectedBackgroundColor: p.accent, selectedForegroundColor: p.accentFg, backgroundColor: Theme.of(context).colorScheme.secondaryContainer),
        segments: const [ButtonSegment(value: false, label: Text('Our glass')), ButtonSegment(value: true, label: Text('M3 Expressive'))],
        selected: {expressive},
        onSelectionChanged: (s) => setState(() => expressive = s.first),
      ),
      Row(spacing: 8, children: [
        FilledButton(onPressed: () => setState(() => clicks++), child: const Text('Click me')),
        Expanded(child: Text('Clicked $clicks times')),
        FilledButton.tonal(onPressed: toggleMode, child: Text(p.dark ? 'Light' : 'Dark')),
      ]),
      Row(spacing: 8, children: [
        for (final (name, value) in [('Real glass', false), ('Clear glass', true)])
          ChoiceChip(label: Text(name), selected: clear == value, showCheckmark: false, selectedColor: p.accent, labelStyle: TextStyle(color: clear == value ? p.accentFg : p.fg), onSelected: m3 ? null : (_) => setState(() => clear = value)),
      ]),
      Row(spacing: 8, children: [
        // ignore: deprecated_member_use
        Expanded(child: Slider(year2023: false, value: fill.clamp(0, 0.9), max: 0.9, onChanged: (v) => setState(() => tint = v))),
        const Text('Tint'),
      ]),
      SingleChildScrollView(
        scrollDirection: Axis.horizontal,
        child: Row(spacing: 8, children: [
          for (final (i, q) in widget.palettes.indexed)
            if (q.dark == p.dark)
              InkWell(
                onTap: () => choose(i),
                customBorder: const CircleBorder(),
                child: Container(
                  width: 26,
                  height: 26,
                  padding: const EdgeInsets.all(3),
                  decoration: BoxDecoration(shape: BoxShape.circle, border: Border.all(width: 2, color: i == palette ? p.fg : Colors.transparent)),
                  child: DecoratedBox(decoration: BoxDecoration(shape: BoxShape.circle, color: q.accent)),
                ),
              ),
        ]),
      ),
      Row(spacing: 8, children: [
        Expanded(
          child: TextField(
            controller: draft,
            focusNode: typing,
            onSubmitted: (_) => add(),
            decoration: InputDecoration(hintText: 'New server name', filled: true, border: OutlineInputBorder(borderRadius: BorderRadius.circular(16), borderSide: BorderSide.none)),
          ),
        ),
        FilledButton(onPressed: add, child: const Text('Add')),
      ]),
      Expanded(
        child: Material(
          type: MaterialType.transparency,
          child: ListView.builder(
            padding: EdgeInsets.zero,
            itemExtent: 44,
            itemCount: rows.length,
            itemBuilder: (context, i) {
              final on = i == selected;
              return Padding(
                padding: const EdgeInsets.symmetric(vertical: 2),
                child: Material(
                  color: !on ? Colors.transparent : (m3 ? p.pc : p.accent),
                  borderRadius: BorderRadius.circular(20),
                  child: InkWell(
                    borderRadius: BorderRadius.circular(20),
                    onTap: () => setState(() => selected = i),
                    child: Padding(
                      padding: const EdgeInsets.only(left: 16),
                      child: Align(alignment: Alignment.centerLeft, child: Text(rows[i], maxLines: 1, style: TextStyle(color: !on ? p.fg : (m3 ? p.onPc : p.accentFg)))),
                    ),
                  ),
                ),
              );
            },
          ),
        ),
      ),
    ]);
  }
}

/// A panel of our glass: what is behind it, blurred, and on Impeller bent and lit by shaders/glass.frag.
class Glass extends StatefulWidget {
  const Glass({super.key, required this.program, required this.fill, required this.blur, required this.surface, required this.child});
  final ui.FragmentProgram? program;
  final double fill, blur;
  final Color surface;
  final Widget child;

  @override
  State<Glass> createState() => _GlassState();
}

class _GlassState extends State<Glass> {
  late final ui.FragmentShader? shader = widget.program?.fragmentShader();
  Rect? at;

  @override
  Widget build(BuildContext context) {
    final dpr = MediaQuery.devicePixelRatioOf(context);
    // the shader works in screen pixels, so it needs to know where the panel ended up
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      final box = context.findRenderObject() as RenderBox;
      final now = box.localToGlobal(Offset.zero) & box.size;
      if (now != at) setState(() => at = now);
    });
    ui.ImageFilter filter = ui.ImageFilter.blur(sigmaX: widget.blur, sigmaY: widget.blur, tileMode: TileMode.clamp);
    final s = shader, r = at;
    if (s != null && r != null) {
      var i = 2; // the first two are the engine's
      for (final v in [r.left * dpr, r.top * dpr, r.width * dpr, r.height * dpr, 24 * dpr, dpr, widget.fill, widget.surface.r, widget.surface.g, widget.surface.b]) {
        s.setFloat(i++, v);
      }
      filter = ui.ImageFilter.compose(outer: ui.ImageFilter.shader(s), inner: filter);
    }
    return ClipRRect(
      borderRadius: BorderRadius.circular(24),
      child: BackdropFilter(
        filter: filter,
        child: DecoratedBox(
          decoration: BoxDecoration(color: s == null ? widget.surface.withValues(alpha: widget.fill) : null),
          child: Material(type: MaterialType.transparency, child: widget.child),
        ),
      ),
    );
  }
}

/// The moving backdrop behind everything.
class Backdrop extends CustomPainter {
  Backdrop(this.time, this.p) : super(repaint: time);
  final ValueNotifier<double> time;
  final Palette p;

  @override
  void paint(Canvas canvas, Size size) {
    final w = size.width, h = size.height, t = time.value * 0.25;
    canvas.drawRect(Offset.zero & size, Paint()..color = p.bg);
    void blob(Color c, double x, double y, double r) {
      final centre = Offset(x * w, y * h), radius = r * h;
      canvas.drawCircle(centre, radius, Paint()..shader = ui.Gradient.radial(centre, radius, [c, c, c.withValues(alpha: 0)], [0, 0.82, 1]));
    }

    final a = p.accent;
    blob(a, 0.28 + 0.14 * math.sin(t), 0.34 + 0.12 * math.cos(t * 1.3), 0.24);
    blob(Color.from(alpha: 1, red: a.g, green: a.b, blue: a.r), 0.72 + 0.10 * math.cos(t * 0.8), 0.66 + 0.16 * math.sin(t * 1.1), 0.29);
    blob(Color.from(alpha: 1, red: a.b, green: a.r, blue: a.g), 0.55 + 0.25 * math.sin(t * 0.6), 0.14, 0.13);
    final stripe = Paint()
      ..color = Color.from(alpha: 0.22, red: 1 - p.bg.r, green: 1 - p.bg.g, blue: 1 - p.bg.b)
      ..strokeWidth = h / 9 * 0.05;
    for (var x = 0.0; x < w + h * 0.6; x += h / 9) {
      canvas.drawLine(Offset(x, 0), Offset(x - h * 0.6, h), stripe);
    }
  }

  @override
  bool shouldRepaint(Backdrop old) => old.p != p;
}
