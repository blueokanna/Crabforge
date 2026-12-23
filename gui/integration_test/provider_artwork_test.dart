import 'dart:convert';
import 'dart:io';

import 'package:crabforge/collection_view.dart';
import 'package:crabforge/editors.dart' show ProviderEditor, protocolLabels;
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
    'Provider catalog keeps branded relays separate from configured routes',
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
      home.createSync(recursive: true);
      File('${home.path}/settings.json')
          .writeAsStringSync('{"listen":"127.0.0.1:0"}');

      final dispatcher = tester.binding.platformDispatcher;
      addTearDown(dispatcher.clearLocalesTestValue);
      addTearDown(dispatcher.clearTextScaleFactorTestValue);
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

      Future<void> tapVisible(Finder target) async {
        await waitFor(target);
        await tester.ensureVisible(target);
        await tester.pumpAndSettle();
        expect(target.hitTestable(), findsOneWidget);
        await tester.tap(target.hitTestable());
        await tester.pumpAndSettle();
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

      final en = lookupAppLocalizations(const Locale('en'));
      await waitFor(find.widgetWithText(FilledButton, en.addProvider));
      expect(find.text(en.webProviders), findsNothing);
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
      final providerPage = find.byKey(const PageStorageKey(0));
      final providerScroll = find
          .descendant(of: providerPage, matching: find.byType(Scrollable))
          .first;
      final addPage = find.byKey(const PageStorageKey('add-provider'));
      final addScroll = find
          .descendant(of: addPage, matching: find.byType(Scrollable))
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

      for (final (size, scale, code) in [
        (const Size(1200, 800), 1.0, 'en'),
        (const Size(420, 680), 1.4, 'zh'),
      ]) {
        final locale = Locale(code);
        final strings = lookupAppLocalizations(locale);
        dispatcher.localesTestValue = [locale];
        dispatcher.textScaleFactorTestValue = scale;
        tester.view.physicalSize = size;
        await tester.pumpAndSettle();
        await tapVisible(
          find.widgetWithText(FilledButton, strings.addProvider),
        );
        if (code == 'en') {
          final search = find.descendant(
            of: addPage,
            matching: find.byType(SearchBar),
          );
          await tester.enterText(search, 'api.perplexity.ai');
          await tester.pumpAndSettle();
          expect(
            find.widgetWithText(CollectionTile, 'Perplexity / Sonar'),
            findsOneWidget,
          );
          expect(find.text(strings.webProviders), findsNothing);
          await tester.enterText(search, '');
          FocusManager.instance.primaryFocus?.unfocus();
          await tester.pumpAndSettle();
        }
        final relay = find.widgetWithText(
          OutlinedButton,
          strings.webSite('Perplexity'),
        );
        final directApi = find.byKey(const ValueKey('choose-direct-api'));
        await tester.scrollUntilVisible(directApi, 160, scrollable: addScroll);
        await tapVisible(directApi);
        final chooser = find.byKey(const ValueKey('direct-api-providers'));
        await waitFor(chooser);
        await tapVisible(
          find.descendant(
            of: chooser,
            matching: find.widgetWithText(ListTile, 'Perplexity / Sonar'),
          ),
        );
        final editor = find.byType(ProviderEditor);
        await waitFor(editor);
        final preset = tester.widget<ProviderEditor>(editor).initialPreset;
        expect(preset?['id'], 'perplexity');
        expect(preset?['endpoints']?['chat'], 'https://api.perplexity.ai');
        await tapVisible(
          find.descendant(
            of: editor,
            matching: find.widgetWithText(TextButton, strings.cancel),
          ),
        );
        await tester.scrollUntilVisible(relay, 200, scrollable: addScroll);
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
          await tapVisible(relay);
          await waitFor(providerPage);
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
        } else {
          final back = find.widgetWithText(TextButton, strings.providers);
          await tester.scrollUntilVisible(back, -220, scrollable: addScroll);
          await tapVisible(back);
        }
      }

      dispatcher.localesTestValue = [const Locale('en')];
      dispatcher.clearTextScaleFactorTestValue();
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
      await tester.tap(
        find.widgetWithText(FilledButton, strings.customProvider),
      );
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
      await waitFor(providerPage);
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

      Future<void> navigate(String label) async {
        await tester.tap(
          find.widgetWithText(NavigationDrawerDestination, label),
        );
        await tester.pumpAndSettle();
      }

      await navigate(strings.gateway);
      await tester.tap(find.widgetWithText(FilledButton, strings.start));
      await waitFor(find.widgetWithText(FilledButton, strings.stop));
      addTearDown(() => native.setRunning(on_: false));
      final address = jsonDecode(await native.status())['address'];
      final key = await native.gatewayKey();
      final client = HttpClient();
      addTearDown(() => client.close(force: true));
      Future<String> gatewayModels() async {
        final request = await client.getUrl(
          Uri.parse('http://$address/v1/models'),
        );
        request.headers.set(HttpHeaders.authorizationHeader, 'Bearer $key');
        final response = await request.close();
        expect(response.statusCode, HttpStatus.ok);
        return utf8.decoder.bind(response).join();
      }

      expect(await gatewayModels(), contains('fixture/test-model'));
      await navigate(strings.providers);
      final routing = find.byKey(const ValueKey('provider-routing-fixture'));
      await tester.scrollUntilVisible(routing, 120, scrollable: providerScroll);
      await tester.ensureVisible(routing);
      await tester.tap(routing.hitTestable());
      final deadline = DateTime.now().add(const Duration(seconds: 10));
      while (tester.widget<Switch>(routing).value &&
          DateTime.now().isBefore(deadline)) {
        await tester.pump(const Duration(milliseconds: 50));
      }
      expect(tester.widget<Switch>(routing).value, isFalse);
      expect(jsonDecode(await native.configuration())['disabled_providers'], [
        'fixture',
      ]);
      expect(await gatewayModels(), isNot(contains('fixture/test-model')));

      await navigate(strings.gateway);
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
