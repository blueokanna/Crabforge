import 'dart:convert';
import 'dart:io';
import 'dart:ui' as ui;

import 'package:crabforge/appearance.dart';
import 'package:crabforge/collection_view.dart';
import 'package:crabforge/editors.dart' show GroupStrategy;
import 'package:crabforge/integration_icon.dart';
import 'package:crabforge/l10n/app_localizations.dart';
import 'package:crabforge/language.dart';
import 'package:crabforge/main.dart';
import 'package:crabforge/src/rust/api.dart' as native;
import 'package:crabforge/subscription_connection.dart';
import 'package:crabforge/workspace.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_svg/flutter_svg.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';

import 'desktop_widgets.dart';

void main() {
  final binding = IntegrationTestWidgetsFlutterBinding.ensureInitialized();
  testDesktopWidgets('Windows console pages adapt to both navigation layouts', (
    tester,
  ) async {
    final home = Directory(Platform.environment['CRABFORGE_HOME'] ?? '');
    if (!home.uri.pathSegments.any(
      (s) => s.startsWith('crabforge-gui-test-'),
    )) {
      throw StateError('Use an isolated crabforge-gui-test-* data directory');
    }
    final settings = File('${home.path}/settings.json');
    final restart = Platform.environment['CRABFORGE_RESTART_CHECK'] == '1';
    var refreshedModel = 'gpt-refresh-1200';
    expect(settings.existsSync(), restart);
    if (!restart) {
      final directory = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
      addTearDown(() => directory.close(force: true));
      directory.listen((request) async {
        if (request.uri.path != '/v1/models') {
          request.response.statusCode = HttpStatus.notFound;
          await request.response.close();
          return;
        }
        request.response.headers.contentType = ContentType.json;
        request.response.write(
          jsonEncode({
            'data': [
              {
                'id': 'gpt-4.1',
                'reasoning_levels': ['low', 'high'],
              },
              {'id': refreshedModel},
              {'id': 'unmatched'},
            ],
          }),
        );
        await request.response.close();
      });
      home.createSync(recursive: true);
      settings.writeAsStringSync(
        jsonEncode({
          'listen': '127.0.0.1:0',
          'providers': [
            for (final (id, model) in [
              ('openai', 'gpt-4.1'),
              ('anthropic', 'claude-sonnet-4'),
              ('google', 'gemini-2.5-flash'),
            ])
              {
                'id': id,
                'models': [model],
                if (id == 'openai')
                  'rate_windows': [
                    {
                      'start': '22:00',
                      'end': '02:00',
                      'days': [7],
                      'rate': 0.75,
                      'models': [model],
                    },
                  ],
                'endpoints': {
                  'chat': 'http://127.0.0.1:1/v1',
                  if (id == 'openai')
                    'models_url':
                        'http://127.0.0.1:${directory.port}/v1/models',
                },
                if (id == 'openai')
                  'model_reasoning_levels': {
                    model: ['low', 'high'],
                  },
              },
          ],
          'groups': {
            'review': ['openai/gpt-4.1', 'anthropic/claude-sonnet-4'],
          },
        }),
      );
    }
    final output = Platform.environment['CRABFORGE_LAYOUT_CAPTURES'];
    final capture = GlobalKey();
    tester.binding.platformDispatcher.localesTestValue = [const Locale('en')];
    addTearDown(tester.binding.platformDispatcher.clearLocalesTestValue);
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(1200, 800);
    await tester.pumpWidget(
      RepaintBoundary(key: capture, child: const CrabforgeApp()),
    );
    final addProvider = find.text('Add provider');
    final loadError = find.byType(SelectableText);
    final deadline = DateTime.now().add(const Duration(seconds: 20));
    while (addProvider.evaluate().isEmpty &&
        loadError.evaluate().isEmpty &&
        DateTime.now().isBefore(deadline)) {
      await tester.pump(const Duration(milliseconds: 100));
    }
    expect(
      addProvider,
      findsOneWidget,
      reason: tester
          .widgetList<SelectableText>(loadError)
          .map((text) => text.data)
          .join('\n'),
    );
    expect(
      find.descendant(
        of: find.byType(WorkspaceBrand),
        matching: find.byType(Image),
      ),
      findsOneWidget,
    );
    final fontMenu = find.byKey(const ValueKey('font-picker'));
    final catalog = jsonDecode(
      await native.catalogPrice(
        configuration: await native.configuration(),
        id: 'openai/gpt-6-astra',
      ),
    );
    expect(catalog['prices']['input'], 10);
    expect(catalog['tiers'].single['above'], 272000);
    expect(catalog['tiers'].single['prices']['input'], 20);
    ThemeData activeTheme() => Theme.of(tester.element(fontMenu));
    Future<void> expectFont(WorkspaceFont font) async {
      final deadline = DateTime.now().add(const Duration(seconds: 10));
      while (activeTheme().textTheme.bodyMedium!.fontFamily != font.family &&
          DateTime.now().isBefore(deadline)) {
        await tester.pump(const Duration(milliseconds: 50));
      }
      expect(activeTheme().textTheme.bodyMedium!.fontFamily, font.family);
      expect(await native.uiFont(), font.preference);
      await tester.pumpAndSettle();
    }

    if (restart) {
      await expectFont(WorkspaceFont.harmonyOs);
      return;
    }

    final strings = lookupAppLocalizations(const Locale('en'));
    final openCatalog = find.widgetWithText(FilledButton, strings.addProvider);
    await tester.tap(openCatalog);
    await tester.pumpAndSettle();
    for (final (client, isAntigravity, connect) in [
      ('codex', false, strings.chatgptConnect),
      ('agy', true, strings.accountUsage),
    ]) {
      final card = find.byWidgetPredicate(
        (widget) =>
            widget is SubscriptionConnection &&
            widget.antigravity == isAntigravity,
      );
      final installed = await native.desktopClientExecutable(client: client);
      final action = find.descendant(
        of: card,
        matching: find.widgetWithText(
          FilledButton,
          installed == null ? strings.clientInstallGuide : connect,
        ),
      );
      final deadline = DateTime.now().add(const Duration(seconds: 10));
      while (action.evaluate().isEmpty && DateTime.now().isBefore(deadline)) {
        await tester.pump(const Duration(milliseconds: 50));
      }
      expect(tester.widget<FilledButton>(action).onPressed, isNotNull);
    }
    await tester.tap(find.widgetWithText(TextButton, strings.providers));
    await tester.pumpAndSettle();
    Finder artwork(String name) => find.byWidgetPredicate(
      (widget) =>
          widget is SvgPicture &&
          (widget.bytesLoader as SvgAssetLoader).assetName == 'brands/$name',
    );
    Future<void> revealProvider(String id) async {
      final scroll = find
          .descendant(
            of: find.byType(CustomScrollView),
            matching: find.byType(Scrollable),
          )
          .first;
      await tester.scrollUntilVisible(find.text(id), 210, scrollable: scroll);
      await tester.pumpAndSettle();
    }

    await revealProvider('google');
    for (final icon in ['openai.svg', 'claude-color.svg', 'gemini-color.svg']) {
      expect(
        find.descendant(
          of: find.byType(CollectionTile),
          matching: artwork(icon),
        ),
        findsOneWidget,
      );
    }
    Scrollable.of(tester.element(find.text('google'))).position.jumpTo(0);
    await tester.pumpAndSettle();
    List<String> labels(AppLocalizations strings) => [
      strings.providers,
      strings.routes,
      strings.groups,
      strings.gateway,
    ];
    final pages = labels(strings);
    Finder navigation(int width) => find.byType(
      width >= workspaceWideBreakpoint ? NavigationDrawer : NavigationBar,
    );
    Future<void> openPage(Finder nav, String label) async {
      final destination = find.descendant(of: nav, matching: find.text(label));
      if (destination.evaluate().isEmpty) {
        await tester.tap(find.byKey(const ValueKey('gateway-menu')));
        await tester.pumpAndSettle();
        await tester.tap(find.widgetWithText(MenuItemButton, label));
      } else {
        await tester.tap(destination.first);
      }
      await tester.pumpAndSettle(const Duration(milliseconds: 16));
    }

    Future<void> saveCapture(String path) async {
      final boundary =
          capture.currentContext!.findRenderObject()! as RenderRepaintBoundary;
      final image = await boundary.toImage();
      try {
        final bytes = (await image.toByteData(format: ui.ImageByteFormat.png))!;
        final file = File(path);
        await file.parent.create(recursive: true);
        await file.writeAsBytes(
          bytes.buffer.asUint8List(bytes.offsetInBytes, bytes.lengthInBytes),
        );
      } finally {
        image.dispose();
      }
    }

    if (Platform.environment['CRABFORGE_LAYOUT_PROFILE']
        case final String file) {
      expect(kProfileMode, isTrue);
      binding.framePolicy = LiveTestWidgetsFlutterBindingFramePolicy.fullyLive;
      final nav = navigation(1200);
      for (final label in pages) {
        await openPage(nav, label);
      }
      final timings = <ui.FrameTiming>[];
      final collect = timings.addAll;
      binding.addTimingsCallback(collect);
      try {
        await binding.watchPerformance(() async {
          timings.clear();
          for (var round = 0; round < 4; round++) {
            for (final label in pages) {
              await openPage(nav, label);
            }
          }
        });
      } finally {
        binding.removeTimingsCallback(collect);
      }
      await File(file).writeAsString(
        const JsonEncoder.withIndent('  ').convert({
          ...?binding.reportData,
          'frames': [
            for (final frame in timings)
              {
                'build_us': frame.buildDuration.inMicroseconds,
                'raster_us': frame.rasterDuration.inMicroseconds,
                'span_us': frame.totalSpan.inMicroseconds,
              },
          ],
        }),
      );
      return;
    }

    addTearDown(
      tester.binding.platformDispatcher.clearPlatformBrightnessTestValue,
    );
    final wideNav = navigation(1200);
    final accessibility = tester.binding.platformDispatcher;
    addTearDown(accessibility.clearAccessibilityFeaturesTestValue);
    addTearDown(accessibility.clearTextScaleFactorTestValue);
    accessibility.accessibilityFeaturesTestValue =
        const FakeAccessibilityFeatures(
          highContrast: true,
          disableAnimations: true,
        );
    accessibility.textScaleFactorTestValue = 1.4;
    await tester.pumpAndSettle();
    await tester.tap(openCatalog);
    await tester.pumpAndSettle();
    final cards = find.byType(SubscriptionConnection);
    expect(
      tester.getTopLeft(cards.last).dy,
      greaterThan(tester.getBottomLeft(cards.first).dy),
    );
    expect(
      find.descendant(of: cards, matching: find.byType(AnimatedSize)),
      findsNothing,
    );
    Finder accountAction(String label) =>
        find.descendant(of: cards.first, matching: find.text(label));
    final actions = [
      if (accountAction(strings.codexLocalAdd).evaluate().isNotEmpty)
        strings.codexLocalAdd,
      if (accountAction(strings.chatgptConnect).evaluate().isNotEmpty) ...[
        strings.chatgptConnect,
        strings.chatgptUseDeviceCode,
      ] else ...[
        strings.clientInstallGuide,
        strings.reload,
      ],
    ];
    Focus.of(tester.element(accountAction(actions.first))).requestFocus();
    await tester.pumpAndSettle();
    for (final label in actions.skip(1)) {
      await tester.sendKeyEvent(LogicalKeyboardKey.tab);
      await tester.pumpAndSettle();
      expect(Focus.of(tester.element(accountAction(label))).hasFocus, isTrue);
    }
    if (output != null) await saveCapture('$output/accounts-high-contrast.png');
    FocusManager.instance.primaryFocus?.unfocus();
    accessibility.clearTextScaleFactorTestValue();
    accessibility.clearAccessibilityFeaturesTestValue();
    await tester.pumpAndSettle();
    await openPage(wideNav, strings.clients);
    final copyRoot = find.byWidgetPredicate(
      (widget) => widget is IconButton && widget.tooltip == strings.copyRoot,
    );
    expect(tester.widget<IconButton>(copyRoot).onPressed, isNull);
    expect(find.text(strings.clientAddressPending), findsOneWidget);
    await openPage(wideNav, strings.gateway);
    final localPeer = await native.nodeId();
    expect(find.text('/p2p/$localPeer'), findsOneWidget);
    expect(find.byTooltip(strings.copyBase), findsNothing);
    final gatewayButton = find.widgetWithText(FilledButton, strings.start);
    await tester.tap(gatewayButton);
    final stopGateway = find.widgetWithText(FilledButton, strings.stop);
    final gatewayDeadline = DateTime.now().add(const Duration(seconds: 10));
    while (stopGateway.evaluate().isEmpty &&
        DateTime.now().isBefore(gatewayDeadline)) {
      await tester.pump(const Duration(milliseconds: 50));
    }
    expect(stopGateway, findsOneWidget);
    final address = (jsonDecode(await native.status()) as Map)['address'];
    final local = Uri.parse('http://$address');
    expect(local.host, '127.0.0.1');
    expect(local.port, greaterThan(0));
    expect(find.text('$local/v1'), findsOneWidget);
    if (output != null) {
      tester.binding.platformDispatcher.platformBrightnessTestValue =
          Brightness.dark;
      tester.view.physicalSize = const Size(1200, 840);
      await tester.pumpAndSettle();
      await saveCapture('$output/en-gateway.png');
      tester.view.physicalSize = const Size(1200, 800);
      await tester.pumpAndSettle();
    }
    await openPage(wideNav, strings.clients);
    expect(tester.widget<IconButton>(copyRoot).onPressed, isNotNull);
    expect(find.text('$local/agent/claude'), findsOneWidget);
    final codexTile = find.byKey(const ValueKey('client-codex'));
    await tester.ensureVisible(codexTile);
    await tester.pumpAndSettle();
    expect(
      find.descendant(of: codexTile, matching: artwork('codex-color.svg')),
      findsOneWidget,
    );
    await tester.tap(codexTile);
    await tester.pumpAndSettle();
    expect(find.text('$local/agent/codex'), findsOneWidget);
    final picker = find.byType(DropdownMenu<String>);
    final pickerField = find.descendant(
      of: picker,
      matching: find.byType(TextField),
    );
    expect(tester.widget<TextField>(pickerField).controller!.text, 'Codex');
    await tester.enterText(pickerField, 'Claude Code');
    await tester.pumpAndSettle();
    await tester.tap(
      find
          .descendant(
            of: find.byType(MenuItemButton),
            matching: find.text('Claude Code'),
          )
          .hitTestable(),
    );
    await tester.pumpAndSettle();
    expect(find.text('$local/agent/claude'), findsOneWidget);
    await openPage(wideNav, strings.gateway);
    await tester.tap(stopGateway);
    final stopDeadline = DateTime.now().add(const Duration(seconds: 10));
    while (find.byTooltip(strings.copyBase).evaluate().isNotEmpty &&
        DateTime.now().isBefore(stopDeadline)) {
      await tester.pump(const Duration(milliseconds: 50));
    }
    expect(find.byTooltip(strings.copyBase), findsNothing);
    await tester.pumpAndSettle();

    Finder layoutToggle(bool grid) => find.byWidgetPredicate(
      (widget) =>
          widget is IconButton &&
          widget.tooltip == (grid ? strings.listView : strings.gridView) &&
          widget.onPressed != null,
      description:
          'enabled ${grid ? strings.listView : strings.gridView} button',
    );
    for (final brightness in Brightness.values) {
      tester.binding.platformDispatcher.platformBrightnessTestValue =
          brightness;
      for (final width in [1200, 560]) {
        tester.view.physicalSize = Size(width.toDouble(), 800);
        await tester.pumpAndSettle();
        expect(activeTheme().brightness, brightness);
        final nav = navigation(width);
        expect(nav, findsOneWidget);
        for (final label in pages) {
          await openPage(nav, label);
          for (final grid in [false, true]) {
            final toggle = layoutToggle(grid);
            expect(
              toggle,
              findsOneWidget,
              reason: '$brightness / $width / $label',
            );
            expect(tester.takeException(), isNull);
            if (label == strings.gateway && width == 1200 && grid) {
              for (final help in [
                strings.requestRedactionHelp,
                strings.usageHistoryHelp,
              ]) {
                final text = find.text(help);
                final card = find
                    .ancestor(of: text, matching: find.byType(Card))
                    .first;
                expect(
                  tester.getRect(text).bottom,
                  lessThanOrEqualTo(tester.getRect(card).bottom),
                );
              }
            }
            if (output != null) {
              await saveCapture(
                '$output/${brightness.name}/$width-${pages.indexOf(label)}-${grid ? 'grid' : 'list'}.png',
              );
            }
            await tester.tap(toggle);
            final deadline = DateTime.now().add(const Duration(seconds: 10));
            final next = layoutToggle(!grid);
            while (next.evaluate().isEmpty &&
                DateTime.now().isBefore(deadline)) {
              await tester.pump(const Duration(milliseconds: 50));
            }
            expect(
              next,
              findsOneWidget,
              reason: '$brightness / $width / $label',
            );
            await tester.pumpAndSettle();
          }
        }
      }
    }

    Future<void> openProviderAdvanced() async {
      final advanced = find.widgetWithText(
        SwitchListTile,
        strings.providerAdvanced,
      );
      await tester.ensureVisible(advanced);
      await tester.tap(advanced);
      await tester.pumpAndSettle();
    }

    for (final width in [1200, 560]) {
      tester.view.physicalSize = Size(width.toDouble(), 800);
      tester.binding.platformDispatcher.platformBrightnessTestValue =
          width == 1200 ? Brightness.light : Brightness.dark;
      await tester.pumpAndSettle();
      await openPage(navigation(width), strings.providers);
      await tester.tap(find.widgetWithText(FilledButton, strings.addProvider));
      await tester.pumpAndSettle();
      final presetSearch = find.widgetWithText(
        SearchBar,
        strings.searchPresets,
      );
      await tester.enterText(presetSearch, 'Gemini Express');
      await tester.pumpAndSettle();
      expect(find.widgetWithText(CollectionTile, 'Azure OpenAI'), findsNothing);
      final expressTile = find.widgetWithText(
        CollectionTile,
        'Google Vertex AI / Gemini Express',
      );
      expect(
        find.descendant(
          of: expressTile,
          matching: artwork('vertexai-color.svg'),
        ),
        findsOneWidget,
      );
      await tester.tap(
        find.widgetWithText(FilledButton, strings.customProvider),
      );
      await tester.pumpAndSettle();
      final dropdown = find.byWidgetPredicate(
        (widget) =>
            widget is DropdownMenu &&
            widget.label is Text &&
            (widget.label as Text).data == strings.searchPresets,
      );
      final field = find.descendant(
        of: dropdown,
        matching: find.byType(TextField),
      );
      await tester.tap(field);
      await tester.pumpAndSettle();
      for (final (name, icon) in [
        ('Azure OpenAI', 'azure-color.svg'),
        ('Google Vertex AI / Gemini Express', 'vertexai-color.svg'),
        ('Amazon Bedrock / US East', 'bedrock-color.svg'),
        ('Qwen Cloud', 'qwen-color.svg'),
      ]) {
        final item = find.widgetWithText(MenuItemButton, name).hitTestable();
        expect(
          find.descendant(of: item, matching: artwork(icon)),
          findsOneWidget,
        );
      }
      expect(
        find.descendant(
          of: find
              .widgetWithText(MenuItemButton, 'Remote Gateway')
              .hitTestable(),
          matching: find.byType(IntegrationIcon),
        ),
        findsOneWidget,
      );
      expect(tester.takeException(), isNull);
      if (output != null && width == 1200) {
        await saveCapture('$output/en-presets.png');
      }
      await tester.enterText(field, 'Gemini Express');
      await tester.pumpAndSettle();
      expect(
        find.widgetWithText(MenuItemButton, 'Azure OpenAI').hitTestable(),
        findsNothing,
      );
      await tester.tap(
        find
            .widgetWithText(MenuItemButton, 'Google Vertex AI / Gemini Express')
            .hitTestable(),
      );
      await tester.pumpAndSettle();
      final providerId = find.widgetWithText(TextFormField, strings.providerId);
      expect(providerId, findsNothing);
      await openProviderAdvanced();
      expect(
        tester.widget<TextFormField>(providerId).controller!.text,
        'google-vertex',
      );
      await tester.tap(find.widgetWithText(TextButton, strings.cancel));
      await tester.pumpAndSettle();
    }

    if (output != null) {
      const locale = Locale('zh');
      final zh = lookupAppLocalizations(locale);
      tester.binding.platformDispatcher.localesTestValue = [locale];
      tester.view.physicalSize = const Size(1200, 800);
      for (final (brightness, label, file) in [
        (Brightness.light, zh.providers, 'providers'),
        (Brightness.dark, zh.models, 'models'),
        (Brightness.light, zh.clients, 'clients'),
      ]) {
        tester.binding.platformDispatcher.platformBrightnessTestValue =
            brightness;
        await tester.pumpAndSettle();
        await openPage(wideNav, label);
        if (label == zh.clients) {
          await tester.tap(find.byTooltip(zh.gridView));
          await tester.pumpAndSettle();
        }
        expect(tester.takeException(), isNull);
        await saveCapture('$output/zh-$file.png');
        if (label == zh.clients) {
          await tester.tap(find.byTooltip(zh.listView));
          await tester.pumpAndSettle();
        }
      }
      tester.binding.platformDispatcher.localesTestValue = [const Locale('en')];
      await tester.pumpAndSettle();
    }

    final saveRouteLimits = find.widgetWithText(FilledButton, strings.save);
    final timeoutField = find.widgetWithText(
      TextFormField,
      strings.firstContentSeconds,
    );
    final patienceField = find.widgetWithText(
      TextFormField,
      strings.groupPatienceSeconds,
    );
    Future<void> fillField(Finder field, String text) async {
      await tester.ensureVisible(field);
      await tester.pump();
      await tester.enterText(field, text);
      await tester.pump();
      expect(tester.state<FormFieldState<String>>(field).value, text);
    }

    Future<void> saveAndRead(bool Function(Map) persisted) async {
      FocusManager.instance.primaryFocus?.unfocus();
      await tester.pumpAndSettle();
      expect(saveRouteLimits.hitTestable(), findsOneWidget);
      expect(tester.widget<FilledButton>(saveRouteLimits).onPressed, isNotNull);
      await tester.tap(saveRouteLimits.hitTestable());
      final deadline = DateTime.now().add(const Duration(seconds: 10));
      bool saving() =>
          saveRouteLimits.evaluate().isNotEmpty ||
          !tester.widget<PopupMenuButton<WorkspaceFont>>(fontMenu).enabled;
      await tester.pump();
      while (saving() && DateTime.now().isBefore(deadline)) {
        await tester.pump(const Duration(milliseconds: 50));
      }
      expect(
        !saving() && persisted(jsonDecode(await native.configuration()) as Map),
        isTrue,
        reason: [
          for (final field in tester.stateList<FormFieldState<String>>(
            find.byType(TextFormField),
          ))
            if (field.hasError) field.errorText,
          ...tester
              .widgetList<Text>(
                find.descendant(
                  of: find.byType(SnackBar),
                  matching: find.byType(Text),
                ),
              )
              .map((text) => text.data),
        ].join('\n'),
      );
      await tester.pumpAndSettle(const Duration(milliseconds: 16));
    }

    Future<void> saveLimits(
      int firstContent,
      int patience,
      bool Function(Map) persisted, {
      String? routingRules,
    }) async {
      await fillField(timeoutField, '$firstContent');
      await fillField(patienceField, '$patience');
      if (routingRules != null) {
        final field = find.widgetWithText(
          TextFormField,
          strings.groupRoutingRules,
        );
        await fillField(field, routingRules);
      }
      await saveAndRead(persisted);
    }

    for (final width in [1200, 560]) {
      tester.view.physicalSize = Size(width.toDouble(), 800);
      await tester.pumpAndSettle();
      final nav = navigation(width);
      await openPage(nav, strings.clients);
      final compact = find.widgetWithText(
        OutlinedButton,
        strings.longConversations,
      );
      await tester.ensureVisible(compact);
      await tester.pumpAndSettle();
      await tester.tap(compact.hitTestable());
      await tester.pumpAndSettle();
      final percent = find.byKey(const ValueKey('percent-codex'));
      if (width == 560) {
        expect(tester.state<FormFieldState<String>>(percent).value, '65');
      }
      await fillField(percent, width == 1200 ? '65' : '');
      if (output != null) {
        await saveCapture('$output/compaction-$width.png');
      }
      for (final id in ['grok', 'qwen']) {
        final field = find.byKey(ValueKey('percent-$id'));
        if (width == 560) {
          expect(tester.state<FormFieldState<String>>(field).value, '80');
        }
        await fillField(field, width == 1200 ? '80' : '');
      }
      if (output != null) {
        await saveCapture('$output/compaction-clients-$width.png');
      }
      await saveAndRead(
        (cfg) =>
            cfg['agent_compact_pct']?['codex'] == (width == 1200 ? 65 : null) &&
            cfg['agent_compact_pct']?['grok'] == (width == 1200 ? 80 : null) &&
            cfg['agent_compact_pct']?['qwen'] == (width == 1200 ? 80 : null),
      );
      await openPage(nav, strings.providers);
      await revealProvider('openai');
      await tester.tap(find.text('openai').hitTestable());
      await tester.pumpAndSettle();
      await openProviderAdvanced();
      final providerPatience = width == 1200 ? 7 : 0;
      final rate = find.widgetWithText(TextFormField, strings.priceMultiplier);
      if (width == 1200) {
        await fillField(rate, '0,8');
      } else {
        expect(tester.state<FormFieldState<String>>(rate).value, '0.8');
      }
      await fillField(patienceField, '$providerPatience');
      final interval = width == 1200 ? '10m' : 'off';
      final rules = width == 1200 ? ['gpt-*'] : ['gpt-*', 're:claude-.*'];
      await fillField(
        find.widgetWithText(TextFormField, strings.catalogRefreshInterval),
        interval,
      );
      await fillField(
        find.widgetWithText(TextFormField, strings.catalogAutoInclude),
        rules.join('\n'),
      );
      final decisions = width == 1200
          ? 'https://api.openai.com/v1/decisions'
          : 'http://127.0.0.1:3250/v1';
      final systemOne = 'http://127.0.0.1:3251/$width/systemone';
      for (final (label, value) in [
        (strings.protocolBase('OpenAI Decisions'), decisions),
        (strings.protocolBase('System One'), systemOne),
      ]) {
        await fillField(find.widgetWithText(TextFormField, label), value);
      }
      await saveAndRead(
        (cfg) => (cfg['providers'] as List).any(
          (item) =>
              item['id'] == 'openai' &&
              item['patience'] == providerPatience &&
              item['price_rate'] == 0.8 &&
              item['rate_windows'].single['days'].single == 7 &&
              item['rate_windows'].single['models'].single == 'gpt-4.1' &&
              item['rate_windows'].single['rate'] == 0.75 &&
              item['refresh_every'] == interval &&
              listEquals(item['auto_include'] as List?, rules) &&
              item['endpoints']['decisions'] == decisions &&
              item['endpoints']['systemone'] == systemOne &&
              listEquals(item['model_reasoning_levels']?['gpt-4.1'] as List?, [
                'low',
                'high',
              ]),
        ),
      );
      refreshedModel = 'gpt-refresh-$width';
      final refreshDirectory = find.byTooltip(strings.readModels);
      await tester.ensureVisible(refreshDirectory);
      await tester.tap(refreshDirectory.hitTestable());
      final refreshDeadline = DateTime.now().add(const Duration(seconds: 10));
      Future<List<dynamic>> savedModels() async =>
          (jsonDecode(await native.configuration())['providers'] as List)
                  .singleWhere(
                    (provider) => provider['id'] == 'openai',
                  )['models']
              as List;
      var modelsAfterRefresh = await savedModels();
      while (!modelsAfterRefresh.contains(refreshedModel) &&
          DateTime.now().isBefore(refreshDeadline)) {
        await tester.pump(const Duration(milliseconds: 50));
        modelsAfterRefresh = await savedModels();
      }
      expect(modelsAfterRefresh, contains(refreshedModel));
      expect(modelsAfterRefresh, isNot(contains('unmatched')));
      await openPage(nav, strings.groups);
      final templates = find.widgetWithText(
        TextButton,
        strings.routingTemplates,
      );
      await tester.ensureVisible(templates);
      await tester.pumpAndSettle();
      await tester.tap(templates.hitTestable());
      final choice = find.byKey(const ValueKey('template-fast'));
      final templateDeadline = DateTime.now().add(const Duration(seconds: 10));
      while (choice.evaluate().isEmpty &&
          DateTime.now().isBefore(templateDeadline)) {
        await tester.pump(const Duration(milliseconds: 50));
      }
      await tester.pumpAndSettle();
      expect(find.text(strings.templateNeedsPlan), findsOneWidget);
      expect(find.text(strings.templateHelp), findsOneWidget);
      if (output != null) {
        await saveCapture('$output/templates-$width.png');
      }
      if (width == 1200) {
        await tester.tap(find.widgetWithText(TextButton, strings.cancel));
        await tester.pumpAndSettle();
        expect(
          jsonDecode(await native.configuration())['group_templates'],
          isNull,
        );
      } else {
        await Scrollable.ensureVisible(tester.element(choice), alignment: 0.5);
        await tester.pumpAndSettle();
        await tester.tap(choice.hitTestable());
        await tester.pumpAndSettle();
        await fillField(
          find.byKey(const ValueKey('template-name')),
          'Quick replies',
        );
        await tester.tap(
          find.widgetWithText(FilledButton, strings.createGroup),
        );
        await tester.pumpAndSettle();
        final deadline = DateTime.now().add(const Duration(seconds: 10));
        while (!tester
                .widget<PopupMenuButton<WorkspaceFont>>(fontMenu)
                .enabled &&
            DateTime.now().isBefore(deadline)) {
          await tester.pump(const Duration(milliseconds: 50));
        }
        final cfg = jsonDecode(await native.configuration());
        expect(cfg['group_templates']['fastest-first']['kind'], 'fast');
        expect(cfg['group_labels']['fastest-first'], 'Quick replies');
        expect(cfg['group_quota']['fastest-first'], 'fast');
        expect(cfg['groups']['fastest-first'], hasLength(3));
      }
      await tester.tap(find.text('group/review'));
      await tester.pumpAndSettle();
      await fillField(
        find.byKey(const ValueKey('client-limit-compact')),
        width == 1200 ? '150k' : '',
      );
      final strategy = find.byType(DropdownButtonFormField<GroupStrategy>);
      expect(
        tester.state<FormFieldState<GroupStrategy>>(strategy).value,
        width == 1200 ? GroupStrategy.order : GroupStrategy.smart,
      );
      await Scrollable.ensureVisible(tester.element(strategy), alignment: 0.5);
      await tester.pumpAndSettle();
      await tester.tap(strategy.hitTestable());
      await tester.pumpAndSettle();
      final selectedStrategy = find.descendant(
        of: find.byType(ListView),
        matching: find.text(
          width == 1200 ? strings.quotaSoonest : strings.quotaPace,
        ),
      );
      await tester.ensureVisible(selectedStrategy);
      await tester.pumpAndSettle();
      await tester.tap(selectedStrategy.hitTestable());
      await tester.pumpAndSettle();
      final seconds = width == 1200 ? 2 : -1;
      final patience = width == 1200 ? 10 : -1;
      final tokens = width == 1200 ? 100 : 200;
      final intent = 'Review $width';
      final effort = width == 1200 ? 'medium' : 'high';
      final confidence = width == 1200 ? 0.6 : 0;
      await saveLimits(
        seconds,
        patience,
        (cfg) =>
            cfg['group_first_content']?['review'] == seconds &&
            cfg['model_compact']?['group/review'] ==
                (width == 1200 ? 150000 : null) &&
            cfg['group_quota']?['review'] ==
                (width == 1200 ? 'smart' : 'pace') &&
            cfg['group_patience']?['review'] == patience &&
            cfg['group_rules']?['review']?[0]['tokens'] == tokens &&
            cfg['group_rules']?['review']?[0]['intent'] == intent &&
            cfg['group_rules']?['review']?[0]['useEffort'] == effort &&
            cfg['group_classifiers']?['review']?['effort'] == 'auto' &&
            cfg['group_classifiers']?['review']?['intentSure'] == confidence &&
            cfg['group_classifiers']?['review']?['classifier'] ==
                'openai/gpt-4.1',
        routingRules:
            '{"classifier":"openai/gpt-4.1","effort":"auto","intentSure":$confidence,"rules":[{"use":"openai/gpt-4.1","tokens":$tokens,"intent":"$intent","useEffort":"$effort"}]}',
      );
      await openPage(nav, strings.gateway);
      await tester.tap(find.text(strings.networkSettings));
      await tester.pumpAndSettle();
      final managed = find.byKey(const ValueKey('search-all'));
      final usePlan = width == 1200;
      expect(tester.widget<SwitchListTile>(managed).value, !usePlan);
      await Scrollable.ensureVisible(tester.element(managed), alignment: 0.5);
      await tester.pumpAndSettle();
      expect(find.text(strings.managedSearchHelp), findsOneWidget);
      await tester.tap(find.text(strings.managedSearch).hitTestable());
      await tester.pumpAndSettle();
      expect(tester.widget<SwitchListTile>(managed).value, usePlan);
      if (output != null) {
        await saveCapture('$output/managed-search-$width.png');
      }
      final defaultSeconds = width == 1200 ? 3 : 4;
      final defaultPatience = width == 1200 ? 12 : 0;
      final classifySeconds = width == 1200 ? 8 : 60;
      final classifyField = find.widgetWithText(
        TextFormField,
        strings.classifyTimeoutSeconds,
      );
      await fillField(classifyField, '$classifySeconds');
      await saveLimits(
        defaultSeconds,
        defaultPatience,
        (cfg) =>
            cfg['default_group_first_content'] == defaultSeconds &&
            cfg['default_group_patience'] == defaultPatience &&
            (cfg['search_all'] == true) == usePlan &&
            cfg['classify_timeout'] == classifySeconds,
      );
      expect(tester.takeException(), isNull);
    }

    Future<Finder> openDistillation(AppLocalizations translated) async {
      final sessions = find.widgetWithText(
        TextButton,
        translated.agentSessions,
      );
      await Scrollable.ensureVisible(tester.element(sessions), alignment: 0.5);
      await tester.pumpAndSettle();
      await tester.tap(sessions.hitTestable());
      await tester.pumpAndSettle();
      await tester.tap(
        find.text(translated.automaticDistillation).hitTestable(),
      );
      await tester.pumpAndSettle();
      final dialog = find.widgetWithText(
        AlertDialog,
        translated.automaticDistillation,
      );
      expect(dialog, findsOneWidget);
      expect(
        find.descendant(of: dialog, matching: find.byType(SwitchListTile)),
        findsOneWidget,
      );
      return dialog;
    }

    Future<void> closeDistillation(Finder dialog) async {
      final close = MaterialLocalizations.of(tester.element(dialog))
          .closeButtonLabel;
      await tester.tap(find.descendant(of: dialog, matching: find.text(close)));
      await tester.pumpAndSettle();
      await tester.tap(find.text(close).hitTestable());
      await tester.pumpAndSettle();
    }

    for (final width in [1200, 560]) {
      tester.view.physicalSize = Size(width.toDouble(), 800);
      await tester.pumpAndSettle();
      await openPage(navigation(width), strings.clients);
      final dialog = await openDistillation(strings);
      final toggle = find.descendant(
        of: dialog,
        matching: find.byType(SwitchListTile),
      );
      final save = find.descendant(
        of: dialog,
        matching: find.widgetWithText(FilledButton, strings.save),
      );
      final shouldEnable = width == 1200;
      expect(tester.widget<SwitchListTile>(toggle).value, !shouldEnable);
      if (!shouldEnable) {
        expect(
          find.descendant(of: dialog, matching: find.text('group/review')),
          findsOneWidget,
        );
      }
      await tester.tap(toggle);
      await tester.pumpAndSettle();
      if (shouldEnable) {
        expect(tester.widget<FilledButton>(save).onPressed, isNull);
        await tester.tap(
          find.descendant(
            of: dialog,
            matching: find.widgetWithText(OutlinedButton, strings.models),
          ),
        );
        await tester.pumpAndSettle();
        await tester.tap(find.text('group/review').last.hitTestable());
        await tester.pumpAndSettle();
      }
      expect(tester.widget<FilledButton>(save).onPressed, isNotNull);
      await tester.tap(save);
      await tester.pumpAndSettle();
      final persisted =
          jsonDecode(await native.memoryDistillationStatus()) as Map;
      expect(
        persisted['options']?['model'],
        shouldEnable ? 'group/review' : null,
      );
      if (shouldEnable) {
        expect(
          find.descendant(
            of: dialog,
            matching: find.text(strings.distillationRun),
          ),
          findsOneWidget,
        );
      }
      expect(tester.takeException(), isNull);
      await closeDistillation(dialog);
    }

    final narrowNav = navigation(560);
    for (final code in languageNames.keys) {
      final locale = Locale(code);
      final translated = lookupAppLocalizations(locale);
      tester.binding.platformDispatcher.localesTestValue = [locale];
      await tester.pumpAndSettle();
      for (final label in labels(translated)) {
        await openPage(narrowNav, label);
        expect(tester.takeException(), isNull, reason: '$code / $label');
      }
      await openPage(narrowNav, translated.clients);
      final dialog = await openDistillation(translated);
      expect(
        tester.takeException(),
        isNull,
        reason: '$code / ${translated.automaticDistillation}',
      );
      await closeDistillation(dialog);
    }
    tester.binding.platformDispatcher.localesTestValue = [const Locale('en')];
    await tester.pumpAndSettle();

    final accent = decodeSystemAccent(
      await ServicesBinding.instance.defaultBinaryMessenger.send(
        systemAccentChannel,
        null,
      ),
    );
    expect(accent, isNotNull);
    final dispatcher = tester.binding.platformDispatcher;
    addTearDown(dispatcher.clearAccessibilityFeaturesTestValue);
    dispatcher.accessibilityFeaturesTestValue = const FakeAccessibilityFeatures(
      highContrast: true,
    );
    for (final brightness in Brightness.values) {
      dispatcher.platformBrightnessTestValue = brightness;
      await tester.pumpAndSettle();
      expect(
        activeTheme().colorScheme,
        workspaceTheme(
          brightness,
          WorkspaceFont.googleSans,
          accent: accent,
          highContrast: true,
        ).colorScheme,
      );
    }
    dispatcher.clearAccessibilityFeaturesTestValue();
    await tester.pumpAndSettle();

    Future<Uint8List> renderText(String text, TextStyle style) async {
      final painter = TextPainter(
        text: TextSpan(text: text, style: style),
        textDirection: TextDirection.ltr,
      )..layout();
      final recorder = ui.PictureRecorder();
      painter.paint(Canvas(recorder), const Offset(2, 2));
      painter.dispose();
      final picture = recorder.endRecording();
      try {
        final image = await picture.toImage(192, 40);
        try {
          return (await image.toByteData())!.buffer.asUint8List();
        } finally {
          image.dispose();
        }
      } finally {
        picture.dispose();
      }
    }

    Map<WorkspaceFont, Uint8List> latin = {}, han = {};
    for (final font in [
      WorkspaceFont.harmonyOs,
      WorkspaceFont.googleSans,
      WorkspaceFont.harmonyOs,
    ]) {
      await tester.tap(fontMenu);
      await tester.pumpAndSettle();
      await tester.tap(find.text(font.label));
      await expectFont(font);
      final style = activeTheme().textTheme.bodyMedium!.copyWith(fontSize: 24);
      latin[font] = await renderText('Crabforge', style);
      han[font] = await renderText('网关配置', style);
    }
    expect(
      listEquals(
        latin[WorkspaceFont.googleSans],
        latin[WorkspaceFont.harmonyOs],
      ),
      isFalse,
    );
    expect(
      listEquals(han[WorkspaceFont.googleSans], han[WorkspaceFont.harmonyOs]),
      isTrue,
    );
    expect(han[WorkspaceFont.harmonyOs]!.any((byte) => byte != 0), isTrue);

    final project = Directory('${home.path}/layout-project')..createSync();
    final instructions = File('${project.path}/CLAUDE.md');
    instructions.writeAsStringSync('# Existing instructions\n');
    Future<void> openProjectInstructions() async {
      final button = find.widgetWithText(
        OutlinedButton,
        strings.projectInstructions,
      );
      await Scrollable.ensureVisible(tester.element(button), alignment: 0.5);
      await tester.pumpAndSettle();
      await tester.tap(button.hitTestable());
    }

    await openProjectInstructions();
    await tester.pumpAndSettle();
    final editor = find.byType(AlertDialog);
    final fields = find.descendant(
      of: editor,
      matching: find.byType(TextField),
    );
    Future<void> waitForEdit(String text) async {
      await tester.pump();
      final ready = find.byWidgetPredicate(
        (widget) =>
            widget is TextField &&
            widget.decoration?.labelText == 'Markdown' &&
            widget.enabled == true &&
            widget.controller?.text == text,
      );
      final deadline = DateTime.now().add(const Duration(seconds: 10));
      while (ready.evaluate().isEmpty && DateTime.now().isBefore(deadline)) {
        await tester.pump(const Duration(milliseconds: 50));
      }
      expect(ready, findsOneWidget);
    }

    expect(fields, findsOneWidget);
    await tester.enterText(fields.first, project.path);
    await tester.tap(find.text(strings.openProject));
    await waitForEdit('');
    expect(fields, findsNWidgets(2));
    final save = find.widgetWithText(FilledButton, strings.save);

    instructions.writeAsStringSync('# Updated elsewhere\n');
    await tester.enterText(fields.last, 'Stale edit.');
    await tester.pump();
    expect(tester.widget<FilledButton>(save).onPressed, isNotNull);
    await tester.tap(save);
    await waitForEdit('Stale edit.');
    final messages = tester.widgetList<SelectableText>(
      find.descendant(of: editor, matching: find.byType(SelectableText)),
    );
    expect(
      messages.map((widget) => widget.data),
      contains(contains('instructions changed')),
    );
    expect(instructions.readAsStringSync(), '# Updated elsewhere\n');
    await tester.tap(find.widgetWithText(TextButton, strings.reload));
    await waitForEdit('');

    await tester.tap(fields.last);
    await tester.enterText(fields.last, 'Run the workspace tests.');
    await tester.pump();
    expect(tester.widget<FilledButton>(save).onPressed, isNotNull);
    await tester.tap(save);
    await waitForEdit('Run the workspace tests.');
    expect(
      instructions.readAsStringSync(),
      contains('Run the workspace tests.'),
    );
    await tester.tap(find.text(strings.restoreInstructions));
    await tester.pumpAndSettle();
    await tester.tap(
      find.widgetWithText(FilledButton, strings.restoreInstructions),
    );
    await waitForEdit('');
    await tester.pumpAndSettle();
    expect(instructions.readAsStringSync(), '# Updated elsewhere\n');

    await tester.tap(find.widgetWithText(TextButton, 'Close'));
    await tester.pumpAndSettle();
    final projectInstructions = File('${project.path}/AGENTS.md');
    projectInstructions.writeAsStringSync('# Before\r\n');
    final agentSelector = find.byType(DropdownMenu<String>);
    tester.widget<DropdownMenu<String>>(agentSelector).onSelected!('agy');
    await tester.pumpAndSettle();
    await openProjectInstructions();
    await tester.pumpAndSettle();
    await tester.enterText(fields.first, project.path);
    await tester.tap(find.text(strings.openProject));
    await waitForEdit('');
    await tester.enterText(fields.last, 'Follow the workspace instructions.');
    await tester.pump();
    await tester.tap(save);
    await waitForEdit('Follow the workspace instructions.');
    expect(projectInstructions.readAsStringSync(), contains('# Before\r\n'));
    expect(
      projectInstructions.readAsStringSync(),
      contains('Follow the workspace instructions.\r\n'),
    );
    await tester.tap(find.widgetWithText(TextButton, 'Close'));
    await tester.pumpAndSettle();

    final openMemory = find.widgetWithText(TextButton, strings.memoryLibrary);
    final clientScroll = Scrollable.of(tester.element(openMemory)).position;
    await Scrollable.ensureVisible(tester.element(openMemory), alignment: 0.5);
    await tester.pumpAndSettle();
    await tester.tap(openMemory.hitTestable());
    await tester.pumpAndSettle();
    await tester.tap(find.widgetWithText(FilledButton, strings.addMemory));
    await tester.pumpAndSettle();
    const memory = 'Use one isolated configuration for each run.';
    await tester.enterText(
      find.byWidgetPredicate(
        (widget) =>
            widget is TextField && widget.decoration?.labelText == 'Markdown',
      ),
      memory,
    );
    final key = await tester.runAsync(
      () => native.memoryProjectKey(project: project.path),
    );
    expect(key, isNotNull);
    await tester.enterText(
      find.widgetWithText(TextField, strings.memoryScope),
      'project:$key',
    );
    await tester.ensureVisible(save);
    await tester.tap(save);
    final memoryTile = find.widgetWithText(ListTile, memory);
    final memoryDeadline = DateTime.now().add(const Duration(seconds: 10));
    while (memoryTile.evaluate().isEmpty &&
        DateTime.now().isBefore(memoryDeadline)) {
      await tester.pump(const Duration(milliseconds: 50));
    }
    expect(memoryTile, findsOneWidget);
    expect(Directory('${home.path}/memory').listSync().single, isA<File>());
    final memoryDialog = find.byType(Dialog);
    final wasGrid = find
        .descendant(of: memoryDialog, matching: find.byType(GridView))
        .evaluate()
        .isNotEmpty;
    await tester.pumpAndSettle();
    await tester.tap(
      find.descendant(
        of: memoryDialog,
        matching: find.byTooltip(wasGrid ? strings.listView : strings.gridView),
      ),
    );
    await tester.pumpAndSettle();
    expect(
      find.descendant(
        of: memoryDialog,
        matching: wasGrid ? find.byType(ListView) : find.byType(GridView),
      ),
      findsOneWidget,
    );
    await tester.tap(find.widgetWithText(TextButton, 'Close'));
    await tester.pumpAndSettle();
    clientScroll.jumpTo(clientScroll.minScrollExtent);
    await tester.pumpAndSettle();
    await tester.tap(find.text(strings.projectInstructions));
    await tester.pumpAndSettle();
    await tester.enterText(fields.first, project.path);
    await tester.tap(find.text(strings.openProject));
    await waitForEdit('Follow the workspace instructions.');
    await tester.tap(find.text(strings.projectMemory));
    final publish = find.widgetWithText(FilledButton, strings.publishMemory);
    final publicationDeadline = DateTime.now().add(const Duration(seconds: 10));
    while (publish.evaluate().isEmpty &&
        DateTime.now().isBefore(publicationDeadline)) {
      await tester.pump(const Duration(milliseconds: 50));
    }
    expect(find.textContaining('- $memory'), findsOneWidget);
    await tester.pumpAndSettle();
    await tester.tap(publish);
    await waitForEdit('Follow the workspace instructions.');
    expect(projectInstructions.readAsStringSync(), contains('- $memory\r\n'));
  });
}
