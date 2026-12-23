// Renders the page to PNGs without a window: `flutter test --update-goldens`. No Impeller there, so no glass shader.
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart' show TextField;
import 'package:turbo_flutter/main.dart';

void main() {
  setUpAll(() async {
    for (final (family, files) in [('Inter', ['Inter-Regular', 'Inter-SemiBold']), ('Roboto', ['Roboto-Regular', 'Roboto-Bold'])]) {
      final loader = FontLoader(family);
      for (final f in files) {
        loader.addFont(File('assets/$f.ttf').readAsBytes().then((b) => ByteData.view(b.buffer)));
      }
      await loader.load();
    }
  });

  testWidgets('the page adds a row and both looks render', (tester) async {
    tester.view.physicalSize = const Size(900, 700);
    tester.view.devicePixelRatio = 1;
    final palettes = parsePalettes(File('assets/tokens.json').readAsStringSync());
    await tester.pumpWidget(TurboApp(palettes: palettes, clock: 3));
    await tester.pumpAndSettle();
    await expectLater(find.byType(TurboApp), matchesGoldenFile('out/glass.png'));
    await tester.tap(find.text('Click me'));
    await tester.enterText(find.byType(TextField), 'My Pi');
    await tester.tap(find.text('Add'));
    await tester.tap(find.text('M3 Expressive'));
    await tester.pumpAndSettle();
    expect(find.text('Clicked 1 times'), findsOneWidget);
    expect(find.text('My Pi'), findsOneWidget);
    expect(find.text('Server 1000'), findsNothing, reason: 'only visible rows are built');
    await expectLater(find.byType(TurboApp), matchesGoldenFile('out/expressive.png'));
  });
}
