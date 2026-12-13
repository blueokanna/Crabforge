import 'dart:convert';
import 'dart:io';

import 'package:crabforge/collection_view.dart';
import 'package:crabforge/editors.dart' show protocolLabels;
import 'package:crabforge/l10n/app_localizations.dart';
import 'package:crabforge/main.dart';
import 'package:crabforge/material_symbols.dart';
import 'package:crabforge/src/rust/api.dart' as native;
import 'package:crabforge/workspace.dart';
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

      AssetImage artwork(Finder parent) {
        final image = tester.widget<Image>(
          find.descendant(of: parent, matching: find.byType(Image)),
        );
        expect(image.color, isNull);
        final provider = image.image;
        return (provider is ResizeImage ? provider.imageProvider : provider)
            as AssetImage;
      }

      await waitFor(
        find.text(lookupAppLocalizations(const Locale('en')).webProviders),
      );
      expect(
        artwork(find.byType(WorkspaceBrand)).keyName,
        'packages/crabforge_assets/crabforge-mark.png',
      );

      final perplexity = find.byWidgetPredicate(
        (widget) =>
            widget is SvgPicture &&
            widget.bytesLoader is SvgAssetLoader &&
            (widget.bytesLoader as SvgAssetLoader).assetName ==
                'brands/perplexity-color.svg',
      );
      final auth = File(
        '${home.path}/web-profiles/perplexity-web/crabforge.web-auth',
      );
      auth.parent.createSync(recursive: true);
      Directory('${auth.parent.path}/Default').createSync();
      auth.writeAsStringSync('connected');
      final webCard = find.byWidgetPredicate(
        (widget) =>
            widget is CollectionTile &&
            widget.title is Text &&
            (widget.title as Text).data == 'perplexity-web',
      );
      final providerScroll = find
          .descendant(
            of: find.byKey(const PageStorageKey(0)),
            matching: find.byType(Scrollable),
          )
          .first;
      Future<void> checkWebActions(AppLocalizations strings) async {
        Finder action(String label) =>
            find.descendant(of: webCard, matching: find.byTooltip(label));
        await waitFor(action(strings.webSignOut));
        expect(action(strings.webSwitchAccount), findsOneWidget);
        expect(action(strings.webLogin), findsNothing);
        expect(
          find.descendant(
            of: action(strings.webSignOut),
            matching: find.byIcon(CrabforgeSymbols.logout),
          ),
          findsOneWidget,
        );
      }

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
        tester.state<ScrollableState>(providerScroll).position.jumpTo(0);
        await tester.pumpAndSettle();
        await tester.scrollUntilVisible(note, 120, scrollable: providerScroll);
        await tester.scrollUntilVisible(
          import,
          120,
          scrollable: providerScroll,
        );
        await tester.pumpAndSettle();
        expect(
          tester.getTopLeft(import).dy - tester.getBottomLeft(note).dy,
          greaterThanOrEqualTo(16),
        );
        final relay = find.widgetWithText(
          OutlinedButton,
          strings.webSite('Perplexity'),
        );
        await tester.scrollUntilVisible(
          relay,
          -240,
          scrollable: providerScroll,
        );
        for (final (site, id) in [
          (strings.doubaoBrand, 'doubao'),
          (strings.qwenBrand, 'qwen'),
          (strings.yuanbaoBrand, 'yuanbao'),
        ]) {
          final provider = find.widgetWithText(
            OutlinedButton,
            strings.webSite(site),
          );
          expect(provider, findsOneWidget);
          expect(
            artwork(provider).keyName,
            'packages/crabforge_assets/brands/$id-web.png',
          );
        }
        expect(
          find.descendant(of: relay, matching: perplexity),
          findsOneWidget,
        );
        final chatglm = find.widgetWithText(
          OutlinedButton,
          strings.webSite('ChatGLM'),
        );
        expect(artwork(chatglm).assetName, 'brands/chatglm.png');

        if (code == 'zh') {
          await tester.tap(relay);
          await tester.pumpAndSettle();
          await tester.scrollUntilVisible(
            webCard,
            240,
            scrollable: providerScroll,
          );
          expect(
            find.descendant(of: webCard, matching: perplexity),
            findsOneWidget,
          );
          await checkWebActions(strings);
        }
      }

      dispatcher.localesTestValue = [const Locale('en')];
      tester.view.physicalSize = const Size(1200, 800);
      final strings = lookupAppLocalizations(const Locale('en'));
      await tester.pumpAndSettle();
      await checkWebActions(strings);
      final quota = find.widgetWithText(OutlinedButton, 'Antigravity CLI');
      await tester.scrollUntilVisible(quota, 240, scrollable: providerScroll);
      await tester.tap(quota);
      await waitFor(find.text(strings.agyUsageHelp));
      expect(find.text('agy usage --json'), findsOneWidget);
      if (Platform.environment['CRABFORGE_TEST_AGY_SIGNED_OUT'] == '1') {
        expect(Platform.environment['USERPROFILE'], home.path);
        expect(Platform.environment['AGY_CLI_FORCE_FILE_TOKEN_STORAGE'], '1');
        final refresh = find.widgetWithText(FilledButton, strings.usageRefresh);
        await waitFor(refresh);
        expect(find.text(strings.agySignInRequired), findsNothing);
        await tester.tap(refresh);
        await waitFor(find.text(strings.agySignInRequired));
        await tester.pumpAndSettle();
        expect(find.textContaining('Error: Please sign in'), findsNothing);
        expect(File('${home.path}/agy-gateway.json').existsSync(), isFalse);
      }
      await tester.tap(find.text('Close'));
      await tester.pumpAndSettle();

      final upstream = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
      addTearDown(() => upstream.close(force: true));
      final catalogRequests = <(String, String?)>[];
      upstream.listen((request) async {
        catalogRequests.add((
          request.uri.path,
          request.headers.value(HttpHeaders.authorizationHeader),
        ));
        request.response.headers.contentType = ContentType.json;
        request.response.write('{"data":[{"id":"test-model"}]}');
        await request.response.close();
      });
      final add = find.widgetWithText(FilledButton, strings.addProvider);
      tester.state<ScrollableState>(providerScroll).position.jumpTo(0);
      await tester.pumpAndSettle();
      expect(add.hitTestable(), findsOneWidget);
      await tester.tap(add);
      await tester.pumpAndSettle();
      Finder input(String label) => find.byWidgetPredicate(
        (widget) =>
            widget is TextField && widget.decoration?.labelText == label,
      );
      await tester.enterText(input(strings.providerId), 'fixture');
      await tester.enterText(
        input(strings.providerApiKey),
        'fixture-provider-key',
      );
      await tester.enterText(
        input(strings.protocolBase(protocolLabels['chat']!)),
        'http://127.0.0.1:${upstream.port}/v1',
      );
      final discover = find.widgetWithText(TextButton, strings.readModels);
      await tester.ensureVisible(discover);
      await tester.tap(discover);
      await waitFor(find.text(strings.modelsRead(1)));
      expect(catalogRequests, [('/v1/models', 'Bearer fixture-provider-key')]);
      final save = find.widgetWithText(FilledButton, strings.save);
      await tester.ensureVisible(save);
      await tester.pumpAndSettle();
      expect(save.hitTestable(), findsOneWidget);
      await tester.tap(save);
      await tester.pumpAndSettle();
      await tester.scrollUntilVisible(
        find.widgetWithText(CollectionTile, 'fixture'),
        120,
        scrollable: providerScroll,
      );
      final saved = File('${home.path}/settings.json').readAsStringSync();
      expect(saved, isNot(contains('fixture-provider-key')));
      final settings = jsonDecode(saved) as Map<String, dynamic>;
      final provider = (settings['providers'] as List).singleWhere(
        (provider) => provider['id'] == 'fixture',
      );
      expect(provider['key_env'], startsWith('CRABFORGE_KEY_'));
      expect(
        File('${home.path}/${provider['key_env']}').readAsStringSync(),
        'fixture-provider-key',
      );
      expect(provider['models'], ['test-model']);
      expect(await native.configuration(), contains('test-model'));

      await tester.tap(
        find.widgetWithText(NavigationDrawerDestination, strings.gateway),
      );
      await tester.pumpAndSettle();
      final webBase = find.widgetWithText(ListTile, strings.webApiBase);
      await waitFor(webBase);
      expect(
        find.descendant(
          of: webBase,
          matching: find.byWidgetPredicate(
            (widget) =>
                widget is SelectableText && widget.data!.endsWith('/v1/web'),
          ),
        ),
        findsOneWidget,
      );
      expect(find.byTooltip(strings.copyWebApiBase), findsOneWidget);
      expect(tester.takeException(), isNull);
    },
  );
}
