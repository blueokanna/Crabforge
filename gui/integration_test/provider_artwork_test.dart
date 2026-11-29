import 'dart:io';

import 'package:crabforge/collection_view.dart';
import 'package:crabforge/l10n/app_localizations.dart';
import 'package:crabforge/main.dart';
import 'package:flutter/material.dart';
import 'package:flutter_svg/flutter_svg.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';

import 'desktop_widgets.dart';

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();
  testDesktopWidgets(
    'Desktop providers show branded relays and spaced import',
    (tester) async {
      final home = Directory(Platform.environment['CRABFORGE_HOME'] ?? '');
      if (!home.uri.pathSegments.any(
            (s) => s.startsWith('crabforge-gui-test-'),
          ) ||
          File('${home.path}/settings.json').existsSync()) {
        throw StateError(
          'Use a new isolated crabforge-gui-test-* data directory',
        );
      }

      final dispatcher = tester.binding.platformDispatcher;
      addTearDown(dispatcher.clearLocalesTestValue);
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);
      dispatcher.localesTestValue = [const Locale('en')];
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 800);
      await tester.pumpWidget(const CrabforgeApp());

      Future<void> waitFor(Finder target) async {
        final deadline = DateTime.now().add(const Duration(seconds: 15));
        while (target.evaluate().isEmpty && DateTime.now().isBefore(deadline)) {
          await tester.pump(const Duration(milliseconds: 80));
        }
        expect(target, findsOneWidget);
      }

      final perplexity = find.byWidgetPredicate(
        (widget) =>
            widget is SvgPicture &&
            widget.bytesLoader is SvgAssetLoader &&
            (widget.bytesLoader as SvgAssetLoader).assetName ==
                'brands/perplexity-color.svg',
      );
      for (final (width, code) in [(1200.0, 'en'), (420.0, 'zh')]) {
        final locale = Locale(code);
        final strings = lookupAppLocalizations(locale);
        dispatcher.localesTestValue = [locale];
        tester.view.physicalSize = Size(width, 800);
        final note = find.widgetWithText(Card, strings.providerHelp);
        final import = find.widgetWithText(
          OutlinedButton,
          strings.importOfflineModel,
        );
        await waitFor(note);
        await tester.pumpAndSettle();
        expect(
          tester.getTopLeft(import).dy - tester.getBottomLeft(note).dy,
          greaterThanOrEqualTo(16),
        );
        final relay = find.widgetWithText(
          OutlinedButton,
          strings.webSite('Perplexity'),
        );
        expect(
          find.descendant(of: relay, matching: perplexity),
          findsOneWidget,
        );
        final chatglm = find.widgetWithText(
          OutlinedButton,
          strings.webSite('ChatGLM'),
        );
        final image = tester.widget<Image>(
          find.descendant(of: chatglm, matching: find.byType(Image)),
        );
        expect((image.image as AssetImage).assetName, 'brands/chatglm.png');

        if (code == 'zh') {
          await tester.ensureVisible(relay);
          await tester.tap(relay);
          final tile = find.byWidgetPredicate(
            (widget) =>
                widget is CollectionTile &&
                widget.title is Text &&
                (widget.title as Text).data == 'perplexity-web',
          );
          await waitFor(tile);
          expect(
            find.descendant(of: tile, matching: perplexity),
            findsOneWidget,
          );
        }
      }
      expect(tester.takeException(), isNull);
    },
  );
}
