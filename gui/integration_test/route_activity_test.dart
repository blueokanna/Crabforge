import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:ui' as ui;

import 'package:crabforge/l10n/app_localizations.dart';
import 'package:crabforge/main.dart';
import 'package:crabforge/quota_history.dart';
import 'package:crabforge/route_activity.dart';
import 'package:crabforge/src/rust/api.dart' as native;
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_svg/flutter_svg.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';

import 'desktop_widgets.dart';

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();
  testDesktopWidgets('Routes follow live gateway fallback and cancellation', (
    tester,
  ) async {
    final home = Directory(Platform.environment['CRABFORGE_HOME'] ?? '');
    if (!home.uri.pathSegments.any(
      (s) => s.startsWith('crabforge-gui-test-'),
    )) {
      throw StateError('Use an isolated crabforge-gui-test-* data directory');
    }
    final upstream = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
    final release = Completer<void>();
    final finish = Completer<void>();
    final abortUpstream = Completer<void>();
    final submitted = <(String, String)>[];
    upstream.listen((request) async {
      final payload = jsonDecode(await utf8.decoder.bind(request).join());
      if (request.uri.path.startsWith('/busy/')) {
        request.response.statusCode = HttpStatus.serviceUnavailable;
      } else if (request.uri.path.startsWith('/cancel/')) {
        await abortUpstream.future;
      } else {
        submitted.add((request.uri.path, payload['model'] as String));
        await release.future;
        request.response.headers.contentType = ContentType(
          'text',
          'event-stream',
        );
        request.response.bufferOutput = false;
        request.response.write(
          'data: {"choices":[{"delta":{"content":"Ready"}}]}\n\n',
        );
        await request.response.flush();
        await finish.future;
        request.response.write(
          'data: {"service_tier":"default","choices":[{"finish_reason":"stop"}],"usage":{"prompt_tokens":20,"completion_tokens":4,"credit":0.01}}\n\ndata: [DONE]\n\n',
        );
      }
      await request.response.close();
    });
    addTearDown(() async {
      if (!release.isCompleted) release.complete();
      if (!finish.isCompleted) finish.complete();
      if (!abortUpstream.isCompleted) abortUpstream.complete();
      await native.setRunning(on_: false);
      await upstream.close(force: true);
    });
    await home.create(recursive: true);
    await File('${home.path}/settings.json').writeAsString(
      jsonEncode({
        'listen': '127.0.0.1:0',
        'usage_history': true,
        'model_prices': {
          'deepseek/review-model': {'input': 2, 'output': 5},
        },
        'providers': [
          for (final (id, path) in [
            ('openai', 'busy'),
            ('deepseek', 'ready'),
            ('google', 'cancel'),
          ])
            {
              'id': id,
              'models': ['review-model'],
              if (id == 'deepseek') ...{
                'upstream_names': {'*': 'relay/*'},
                'catalog_specs': {
                  'review-model': {
                    'credits': {'rate': 0.03, 'rate_was': 0.29},
                  },
                },
              },
              'endpoints': {
                'chat': 'http://127.0.0.1:${upstream.port}/$path',
                if (id == 'deepseek')
                  'responses': 'http://127.0.0.1:${upstream.port}/responses',
              },
            },
        ],
        'groups': {
          'review': ['openai/review-model', 'deepseek/review-model'],
        },
      }),
    );

    final dispatcher = tester.binding.platformDispatcher;
    addTearDown(dispatcher.clearLocalesTestValue);
    addTearDown(dispatcher.clearPlatformBrightnessTestValue);
    addTearDown(dispatcher.clearAccessibilityFeaturesTestValue);
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    dispatcher.localesTestValue = [const Locale('en')];
    dispatcher.platformBrightnessTestValue = Brightness.dark;
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(1280, 880);
    final capture = GlobalKey();
    final captureDir = Platform.environment['CRABFORGE_LAYOUT_CAPTURES'];
    Future<void> screenshot(String name) async {
      if (captureDir == null) return;
      final image =
          await (capture.currentContext!.findRenderObject()!
                  as RenderRepaintBoundary)
              .toImage();
      try {
        final bytes = (await image.toByteData(format: ui.ImageByteFormat.png))!;
        final file = File('$captureDir/$name.png');
        await file.parent.create(recursive: true);
        await file.writeAsBytes(
          bytes.buffer.asUint8List(bytes.offsetInBytes, bytes.lengthInBytes),
        );
      } finally {
        image.dispose();
      }
    }

    await tester.pumpWidget(
      RepaintBoundary(key: capture, child: const CrabforgeApp()),
    );
    final strings = lookupAppLocalizations(const Locale('en'));
    Future<void> waitFor(Finder target) async {
      final deadline = DateTime.now().add(const Duration(seconds: 12));
      while (target.evaluate().isEmpty && DateTime.now().isBefore(deadline)) {
        await tester.pump(const Duration(milliseconds: 80));
      }
      if (target.evaluate().isEmpty) {
        fail('Missing $target. Gateway status: ${await native.status()}');
      }
    }

    Future<void> waitForDismissal(Finder target) async {
      final deadline = DateTime.now().add(const Duration(seconds: 12));
      while (target.evaluate().isNotEmpty &&
          DateTime.now().isBefore(deadline)) {
        await tester.pump(const Duration(milliseconds: 80));
      }
      expect(target, findsNothing);
      await tester.pump(const Duration(milliseconds: 350));
    }

    await waitFor(find.text(strings.addProvider));
    final limits = find.byKey(const ValueKey('provider-limits-deepseek'));
    await tester.ensureVisible(limits);
    await tester.pumpAndSettle();
    await tester.tap(limits);
    final concurrency = find.byKey(
      const ValueKey('provider-limit-max_concurrency'),
    );
    await waitFor(concurrency);
    await tester.pumpAndSettle();
    await tester.enterText(concurrency, '1001');
    await tester.tap(find.text(strings.save));
    await tester.pumpAndSettle();
    expect(concurrency, findsOneWidget);
    await tester.enterText(
      find.byKey(const ValueKey('provider-limit-queue_wait')),
      '15',
    );
    await tester.pumpAndSettle();
    await tester.tap(concurrency);
    await tester.pump();
    await tester.enterText(concurrency, '2');
    await tester.pumpAndSettle();
    expect(find.text('1001'), findsNothing);
    await screenshot('provider-limits');
    tester.view.physicalSize = const Size(560, 760);
    await tester.pumpAndSettle();
    await screenshot('provider-limits-narrow');
    FocusManager.instance.primaryFocus?.unfocus();
    tester.view.physicalSize = const Size(1280, 880);
    await tester.pumpAndSettle();
    final saveLimits = find.widgetWithText(FilledButton, strings.save);
    await tester.ensureVisible(saveLimits);
    await tester.pumpAndSettle();
    await tester.tap(saveLimits.hitTestable());
    await waitForDismissal(concurrency);
    final savedProvider = jsonDecode(
      await File('${home.path}/settings.json').readAsString(),
    )['providers'][1];
    expect(savedProvider['max_concurrency'], 2);
    expect(savedProvider['queue_wait'], 15);
    Future<void> gatewayAction(String label) async {
      await tester.tap(find.byKey(const ValueKey('gateway-menu')));
      final item = find.widgetWithText(MenuItemButton, label);
      await waitFor(item);
      await tester.pump(const Duration(milliseconds: 350));
      await tester.tap(item);
      await waitForDismissal(item);
    }

    await gatewayAction(strings.models);
    await waitFor(find.text('deepseek/review-model'));
    await tester.enterText(find.byType(TextField), 'deepseek/review-model');
    await tester.pump(const Duration(milliseconds: 350));
    await tester.tap(find.byTooltip(strings.modelLimits));
    await waitFor(find.text(strings.modelLimits));
    await tester.pump(const Duration(milliseconds: 350));
    await tester.tap(find.text(strings.modelLimits).first);
    final wire = find.byKey(const ValueKey('model-wire'));
    await waitFor(wire);
    await tester.pump(const Duration(milliseconds: 350));
    expect(find.text('${strings.creditRate} 0.29 → 0.03'), findsOneWidget);
    expect(
      tester.widget<TextField>(wire).decoration?.hintText,
      'relay/review-model',
    );
    await screenshot('model-settings');
    tester.view.physicalSize = const Size(560, 760);
    await tester.pumpAndSettle();
    final api = find.byKey(const ValueKey('model-api'));
    await tester.ensureVisible(api);
    await tester.pumpAndSettle();
    await tester.tap(api);
    await tester.pumpAndSettle();
    await tester.tap(find.text('Chat Completions').last);
    await tester.pumpAndSettle();
    final offer = find.byKey(const ValueKey('offer-fast'));
    await tester.ensureVisible(offer);
    await tester.pumpAndSettle();
    await tester.tap(offer);
    await tester.pumpAndSettle();
    final speed = find.byKey(const ValueKey('model-tier'));
    await tester.ensureVisible(speed);
    await tester.pumpAndSettle();
    await tester.tap(speed);
    await tester.pumpAndSettle();
    await tester.tap(find.text('Fast').last);
    await tester.pumpAndSettle();
    await screenshot('model-tier-narrow');
    final listed = find.byKey(const ValueKey('model-listed-id'));
    await tester.ensureVisible(listed);
    await tester.enterText(listed, 'review-local');
    await tester.ensureVisible(wire);
    await tester.enterText(wire, 'relay/*-fast');
    await tester.pumpAndSettle();
    await screenshot('model-settings-narrow');
    expect(tester.takeException(), isNull);
    await tester.tap(find.text(strings.save));
    await waitForDismissal(wire);
    final renamed = jsonDecode(await native.configuration());
    expect(renamed['providers'][1]['fast_offered'], ['review-local']);
    expect(renamed['model_tiers']['deepseek/review-local'], 'priority');
    tester.view.physicalSize = const Size(1280, 880);
    await tester.pumpAndSettle();
    await gatewayAction(strings.start);
    await tester.tap(
      find.widgetWithText(NavigationDrawerDestination, strings.gateway),
    );
    await tester.pumpAndSettle();
    await waitFor(find.text(strings.running));
    await tester.tap(find.text(strings.gatewayKeys));
    await tester.pumpAndSettle();
    await tester.tap(find.text(strings.keyAdd));
    final clientName = find.byKey(const ValueKey('gateway-client-name'));
    await waitFor(clientName);
    await tester.pump(const Duration(milliseconds: 350));
    await tester.enterText(clientName, 'Test client');
    await tester.pump();
    await tester.tap(find.text(strings.save));
    await waitFor(find.text(strings.keyOnce));
    await tester.pump(const Duration(milliseconds: 350));
    final close = MaterialLocalizations.of(
      tester.element(find.text(strings.keyOnce)),
    ).closeButtonLabel;
    await tester.tap(find.text(close).last);
    await tester.pumpAndSettle();
    await tester.tap(find.text('Test client'));
    await tester.pumpAndSettle();
    final access = find.widgetWithText(SwitchListTile, strings.keyReadOnly);
    await tester.ensureVisible(access);
    await tester.pumpAndSettle();
    await tester.tap(access);
    await tester.pumpAndSettle();
    expect(tester.widget<SwitchListTile>(access).value, isTrue);
    expect(find.text(strings.keyIssuer), findsNothing);
    await tester.tap(access);
    await tester.pumpAndSettle();
    expect(tester.widget<SwitchListTile>(access).value, isFalse);
    final follow = find.text(strings.keyFollow);
    await tester.ensureVisible(follow);
    await tester.pumpAndSettle();
    await tester.tap(follow);
    await tester.pumpAndSettle();
    await tester.tap(find.text(strings.pluginEnabled).last);
    await tester.pumpAndSettle();
    final routing = find.text(strings.keyRoutingFollow);
    await tester.ensureVisible(routing);
    await tester.pumpAndSettle();
    await tester.tap(routing);
    await tester.pumpAndSettle();
    await tester.tap(find.text(strings.rotateMembers).last);
    await tester.pumpAndSettle();
    final tier = find.text(strings.keyTierFollow);
    await tester.ensureVisible(tier);
    await tester.pumpAndSettle();
    await tester.tap(tier);
    await tester.pumpAndSettle();
    await tester.tap(find.text('Fast · priority').last);
    await tester.pumpAndSettle();
    final aliases = find.widgetWithText(ListTile, strings.keyAliases);
    await tester.ensureVisible(aliases);
    await tester.pumpAndSettle();
    await tester.tap(aliases);
    await waitFor(find.text(strings.keyAliasAdd));
    await tester.pumpAndSettle();
    await tester.tap(find.text(strings.keyAliasAdd));
    await tester.pumpAndSettle();
    await tester.tap(find.widgetWithText(ListTile, 'group/review').last);
    await tester.pumpAndSettle();
    final alias = find.byKey(const ValueKey('gateway-alias-0'));
    final saveAlias = find.widgetWithText(FilledButton, strings.save);
    await tester.enterText(alias, 'bad name');
    await tester.pump();
    expect(tester.widget<FilledButton>(saveAlias).onPressed, isNull);
    await tester.enterText(alias, 'Daily');
    await tester.pumpAndSettle();
    await screenshot('key-aliases');
    tester.view.physicalSize = const Size(560, 760);
    await tester.pumpAndSettle();
    await screenshot('key-aliases-narrow');
    expect(tester.takeException(), isNull);
    await tester.tap(saveAlias);
    await tester.pumpAndSettle();
    await waitFor(find.text('Daily'));
    await tester.ensureVisible(access);
    await tester.pumpAndSettle();
    await screenshot('key-access-narrow');
    expect(tester.takeException(), isNull);
    tester.view.physicalSize = const Size(1280, 880);
    await tester.pumpAndSettle();
    await screenshot('key-access');
    for (final (label, value) in [
      (strings.keyConcurrency, '3'),
      (strings.keySessions, '12'),
    ]) {
      final option = find.widgetWithText(ListTile, label);
      await tester.ensureVisible(option);
      await tester.pumpAndSettle();
      await tester.tap(option);
      await tester.pumpAndSettle();
      final field = find.byKey(const ValueKey('gateway-traffic-limit'));
      final save = find.widgetWithText(FilledButton, strings.save);
      await tester.enterText(field, '1001');
      await tester.pump();
      expect(tester.widget<FilledButton>(save).onPressed, isNull);
      await tester.enterText(field, value);
      await tester.pumpAndSettle();
      if (label == strings.keySessions) await screenshot('key-sessions');
      await tester.tap(save);
      await tester.pumpAndSettle();
    }
    final saved = jsonDecode(
      await native.manageGatewayKeys(
        action: 'list',
        id: '',
        name: '',
        models: const [],
        accounts: const [],
      ),
    );
    expect(saved.single['redact'], 'on');
    expect(saved.single['serviceTier'], 'priority');
    expect(saved.single['routing'], 'rotate');
    expect(saved.single['aliases'], {'Daily': 'group/review'});
    expect(saved.single['readOnly'], isFalse);
    expect(saved.single['maxConcurrency'], 3);
    expect(saved.single['maxSessions'], 12);
    await tester.ensureVisible(find.text(strings.keyLimits));
    await tester.pumpAndSettle();
    await tester.tap(find.text(strings.keyLimits));
    final limitTokens = find.byKey(const ValueKey('gateway-limit-tokens'));
    await waitFor(limitTokens);
    await tester.pump(const Duration(milliseconds: 350));
    await tester.tap(find.text('5h'));
    await tester.pump();
    await tester.enterText(limitTokens, '500');
    await tester.pump();
    await tester.tap(find.text(strings.save));
    await tester.pumpAndSettle();
    expect(find.text('5h'), findsOneWidget);
    Future<void> clientAction(String label) async {
      final button = find.widgetWithText(TextButton, label).last;
      await tester.ensureVisible(button);
      await tester.pumpAndSettle();
      await tester.tap(button);
      await tester.pump(const Duration(milliseconds: 350));
    }

    await clientAction(strings.rotateKey);
    await tester.tap(find.widgetWithText(FilledButton, strings.rotateKey));
    await waitFor(find.text(strings.keyOnce));
    await tester.pump(const Duration(milliseconds: 350));
    await tester.tap(find.text(close).last);
    await tester.pumpAndSettle();
    expect(find.text('5h'), findsOneWidget);
    await clientAction(strings.remove);
    await tester.tap(find.widgetWithText(FilledButton, strings.remove));
    await tester.pumpAndSettle();
    expect(find.text('Test client'), findsNothing);
    await tester.tap(find.text(strings.keyAdd));
    await waitFor(clientName);
    await tester.pumpAndSettle();
    await tester.enterText(clientName, 'Temporary client');
    await tester.tap(find.text(strings.keyTemporary));
    await tester.pumpAndSettle();
    final lifetime = find.byKey(const ValueKey('gateway-key-lifetime'));
    await tester.enterText(lifetime, '43201');
    await tester.pump();
    final save = find.widgetWithText(FilledButton, strings.save);
    expect(tester.widget<FilledButton>(save).onPressed, isNull);
    await tester.enterText(lifetime, '30');
    await tester.enterText(
      find.byKey(const ValueKey('gateway-issue-tokens')),
      '500',
    );
    await tester.pumpAndSettle();
    await screenshot('temporary-key');
    await tester.tap(save);
    await waitFor(find.text(strings.keyOnce));
    await tester.pumpAndSettle();
    await tester.tap(find.text(close).last);
    await tester.pumpAndSettle();
    final issued = find.widgetWithText(ExpansionTile, 'Temporary client');
    await waitFor(issued);
    expect(issued, findsOneWidget);
    expect(
      find.descendant(
        of: issued,
        matching: find.textContaining(strings.keyExpiry),
      ),
      findsOneWidget,
    );
    await tester.tap(
      find.descendant(of: issued, matching: find.text('Temporary client')),
    );
    await tester.pumpAndSettle();
    expect(find.text('total'), findsOneWidget);
    expect(find.text(strings.keyIssuer), findsNothing);
    await clientAction(strings.remove);
    await tester.tap(find.widgetWithText(FilledButton, strings.remove));
    await tester.pumpAndSettle();
    await tester.tap(find.text(close));
    await tester.pumpAndSettle();
    final status = jsonDecode(await native.status()) as Map<String, dynamic>;
    final token = await native.gatewayKey();
    expect(token, matches(RegExp(r'^sk-forge-[0-9a-f]{64}$')));
    final clipboard = Completer<String>();
    final messenger = tester.binding.defaultBinaryMessenger;
    messenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
      if (call.method == 'Clipboard.setData' && !clipboard.isCompleted) {
        clipboard.complete(call.arguments['text'] as String);
      }
      return null;
    });
    addTearDown(() {
      messenger.setMockMethodCallHandler(SystemChannels.platform, null);
    });
    await tester.tap(find.text(strings.copyKey));
    await waitFor(find.text(strings.keyCopied));
    expect(await clipboard.future, token);
    messenger.setMockMethodCallHandler(SystemChannels.platform, null);
    ScaffoldMessenger.of(tester.element(find.text(strings.copyKey)))
        .removeCurrentSnackBar();

    Future<HttpClientResponse> send(HttpClient client, String model) async {
      final request = await client.postUrl(
        Uri.parse('http://${status['address']}/agent/agy/v1/chat/completions'),
      );
      request.headers.set(HttpHeaders.authorizationHeader, 'Bearer $token');
      request.headers.set('x-crabforge-session', 'review-session');
      request.write(
        jsonEncode({
          'model': model,
          'service_tier': 'priority',
          'stream': true,
          'messages': [
            {'role': 'user', 'content': 'Review the latest changes.'},
          ],
        }),
      );
      return request.close();
    }

    final client = HttpClient();
    addTearDown(() => client.close(force: true));
    dispatcher.accessibilityFeaturesTestValue =
        const FakeAccessibilityFeatures();
    final routed = send(client, 'group/review');
    routed.ignore();
    await tester.tap(
      find.widgetWithText(NavigationDrawerDestination, strings.routes),
    );
    final graph = find.byType(RouteActivity);
    Finder inGraph(String text) =>
        find.descendant(of: graph, matching: find.text(text));
    await waitFor(inGraph('503 Service Unavailable'));
    await waitFor(inGraph(strings.routeAwaiting));
    expect(inGraph('deepseek'), findsOneWidget);
    expect(inGraph('openai'), findsOneWidget);
    expect(inGraph('Antigravity CLI'), findsOneWidget);
    final antigravityIcons = find.descendant(
      of: graph,
      matching: find.byWidgetPredicate(
        (widget) =>
            widget is SvgPicture &&
            widget.bytesLoader is SvgAssetLoader &&
            (widget.bytesLoader as SvgAssetLoader).assetName ==
                'brands/antigravity-color.svg',
      ),
    );
    expect(antigravityIcons, findsOneWidget);

    await tester.pumpAndSettle();
    final search = find.byType(SearchBar);
    await tester.enterText(search, 'no-matching-route');
    await tester.pumpAndSettle();
    expect(find.text(strings.noMatchingAttempts), findsOneWidget);
    expect(inGraph('deepseek'), findsNothing);
    await tester.enterText(search, '');
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 200));
    expect(inGraph(strings.routeAwaiting), findsOneWidget);
    expect(inGraph('503 Service Unavailable'), findsOneWidget);
    final flights = find.byKey(const ValueKey('route-flights'));
    final canvas = TestRecordingCanvas();
    tester
        .widget<CustomPaint>(flights)
        .painter!
        .paint(canvas, tester.getSize(flights));
    expect(canvas.invocations, isEmpty);
    FocusManager.instance.primaryFocus?.unfocus();

    dispatcher.accessibilityFeaturesTestValue = const FakeAccessibilityFeatures(
      disableAnimations: true,
    );
    await tester.pumpAndSettle();
    expect(MediaQuery.disableAnimationsOf(tester.element(graph)), isTrue);
    tester.view.physicalSize = const Size(420, 880);
    dispatcher.platformBrightnessTestValue = Brightness.light;
    await tester.pumpAndSettle();
    expect(inGraph('deepseek'), findsOneWidget);
    expect(inGraph('openai'), findsNothing);
    expect(tester.takeException(), isNull);

    await screenshot('routes-narrow');
    tester.view.physicalSize = const Size(1280, 880);
    await tester.pumpAndSettle();
    release.complete();
    final response = await routed.timeout(const Duration(seconds: 15));
    expect(response.statusCode, HttpStatus.ok);
    expect(submitted, [('/ready/chat/completions', 'relay/review-local-fast')]);
    await waitFor(inGraph(strings.routeReceiving));
    expect(inGraph('200 OK'), findsNothing);
    await screenshot('routes-receiving');
    finish.complete();
    await response.drain<void>().timeout(const Duration(seconds: 15));
    await waitFor(inGraph('200 OK'));
    await waitFor(find.textContaining(strings.routeFirstToken));
    await waitFor(find.textContaining('${strings.routeTierServed} default'));
    expect(
      find.textContaining('${strings.sentModel} relay/review-local-fast'),
      findsOneWidget,
    );
    expect(find.textContaining('${strings.usageCredits} 0.01'), findsOneWidget);
    expect(
      find.textContaining('${strings.routeTierAsked} priority'),
      findsWidgets,
    );
    expect(
      find.textContaining('${strings.routeUpstreamStop} stop'),
      findsOneWidget,
    );
    expect(find.textContaining('tok/s'), findsWidgets);
    await waitFor(find.text('${strings.tokenInput} 20'));
    expect(find.text('${strings.tokenOutput} 4'), findsOneWidget);
    expect(find.textContaining('USD 0.000060'), findsOneWidget);
    expect(antigravityIcons, findsOneWidget);
    expect(find.byType(SnackBar), findsNothing);
    await tester.tap(find.widgetWithText(TextButton, strings.usageHistory));
    await waitFor(find.text(strings.usageCounts(1, 1, 0, 0)));
    expect(find.text('deepseek/review-local'), findsOneWidget);
    final dialog = find.byType(AlertDialog);
    expect(
      find.descendant(
        of: dialog,
        matching: find.textContaining(
          '${strings.usageCredits} · deepseek 0.01',
        ),
      ),
      findsNWidgets(2),
    );
    expect(
      find.descendant(
        of: dialog,
        matching: find.textContaining('USD 0.000060'),
      ),
      findsNWidgets(2),
    );
    final now = DateTime.now().toUtc();
    // Exercise the largest supported window, including one mid-series refill,
    // so chart inspection and the background decoder run on a full history.
    const count = 6000;
    await File('${home.path}/usage/quota-history.json').writeAsString(
      jsonEncode({
        'deepseek|cf-0123456789abcdef0123456789abcdef': {
          'weekly': [
            for (var i = 0; i < count; i++)
              {
                'at': now
                    .subtract(Duration(minutes: (count - 1 - i) * 2))
                    .toIso8601String(),
                'left': i < count ~/ 2
                    ? 90 - 60 * i / (count ~/ 2)
                    : 61.5 + 35 * (count - 1 - i) / (count ~/ 2 - 1),
              },
          ],
        },
      }),
    );
    await tester.pumpAndSettle();
    await tester.tap(find.text(strings.quotaHistory));
    final chart = find.byType(QuotaHistory);
    await waitFor(find.text(strings.quotaBalance('61.50%')));
    await tester.pumpAndSettle();
    final slider = find.descendant(of: chart, matching: find.byType(Slider));
    expect(tester.widget<Slider>(slider).divisions, count - 1);
    await tester.drag(slider, const Offset(-650, 0));
    await tester.pumpAndSettle();
    expect(find.text(strings.quotaBalance('90.00%')), findsOneWidget);
    await screenshot('quota-history');
    await tester.tap(find.descendant(of: chart, matching: find.text('Close')));
    await tester.pumpAndSettle();

    final dav = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
    addTearDown(() => dav.close(force: true));
    final objects = <String, List<int>>{};
    dav.listen((request) async {
      final path = request.uri.path;
      final response = request.response;
      switch (request.method) {
        case 'PROPFIND':
          expectSync(path, '/dav/magpie/usage/');
          response.statusCode = 207;
          response.write('<multistatus xmlns="DAV:"/>');
        case 'PUT':
          expectSync(request.headers.value('if-none-match'), '*');
          objects[path] = await request.fold<List<int>>(
            [],
            (buf, chunk) => buf..addAll(chunk),
          );
          response.statusCode = 201;
        case 'GET':
          response.headers.set(HttpHeaders.etagHeader, '"snapshot"');
          response.add(objects[path]!);
        default:
          response.statusCode = 405;
      }
      await response.close();
    });
    await tester.tap(find.text(strings.syncUsage));
    await tester.pumpAndSettle();
    await tester.enterText(
      find.widgetWithText(TextField, strings.memorySyncUrl),
      'http://127.0.0.1:${dav.port}/dav/',
    );
    await tester.enterText(
      find.widgetWithText(TextField, strings.memorySyncPassphrase),
      'daily usage test',
    );
    await tester.pumpAndSettle();
    await tester.tap(find.text(strings.memorySyncPreview));
    await waitFor(find.textContaining('.magpie-quotas'));
    expect(objects, isEmpty);
    await tester.tap(find.text(strings.memorySyncApply));
    await waitFor(find.text(strings.memorySyncComplete));
    expect(
      objects.keys.where((k) => k.endsWith('.magpie-usage')),
      hasLength(1),
    );
    expect(
      objects.keys.where((k) => k.endsWith('.magpie-quotas')),
      hasLength(1),
    );
    for (final bytes in objects.values) {
      final text = utf8.decode(bytes);
      expect(jsonDecode(text)['format'], 'magpie-data');
      expect(text, isNot(contains('deepseek')));
    }
    await tester.tap(find.text('Close').hitTestable());
    await waitFor(find.text(strings.thisDevice));
    await tester.pumpAndSettle();
    expect(find.text(strings.sharedUsage), findsOneWidget);
    expect(find.text(strings.usageCounts(1, 1, 0, 0)), findsNWidgets(2));
    await screenshot('usage-by-device');
    tester.view.physicalSize = const Size(520, 760);
    dispatcher.localesTestValue = [const Locale('zh')];
    await tester.pumpAndSettle();
    final zh = lookupAppLocalizations(const Locale('zh'));
    expect(find.text(zh.sharedUsage), findsOneWidget);
    await screenshot('usage-by-device-zh-narrow');
    await tester.tap(find.text(zh.quotaHistory));
    await waitFor(find.text(zh.quotaBalance('61.50%')));
    expect(
      find.text('deepseek · ${zh.quotaDuration('days', '7')} · abcdef'),
      findsOneWidget,
    );
    await tester.pumpAndSettle();
    await screenshot('quota-history-zh-narrow');
    await tester.tap(
      find.descendant(
        of: chart,
        matching: find.text(
          MaterialLocalizations.of(tester.element(chart)).closeButtonLabel,
        ),
      ),
    );
    await tester.pumpAndSettle();
    tester.view.physicalSize = const Size(1280, 880);
    dispatcher.localesTestValue = [const Locale('en')];
    await tester.pumpAndSettle();
    await tester.tap(find.descendant(of: dialog, matching: find.text('Close')));
    await tester.pumpAndSettle();

    dispatcher.localesTestValue = [const Locale('zh')];
    await tester.pumpAndSettle();
    await screenshot('routes-zh');
    tester.view.physicalSize = const Size(560, 760);
    await tester.pumpAndSettle();
    await screenshot('routes-zh-narrow');
    final scrollable = Scrollable.of(tester.element(graph));
    await tester.scrollUntilVisible(
      find.textContaining('relay/review-local-fast'),
      220,
      scrollable: find.byWidget(scrollable.widget),
    );
    await tester.pumpAndSettle();
    await screenshot('routes-zh-details');
    expect(tester.takeException(), isNull);
    scrollable.position.jumpTo(0);
    tester.view.physicalSize = const Size(1280, 880);
    dispatcher.localesTestValue = [const Locale('en')];
    dispatcher.platformBrightnessTestValue = Brightness.dark;
    await tester.pumpAndSettle();
    await screenshot('routes-en');

    for (var i = 0; i < 2; i++) {
      final disconnected = HttpClient();
      addTearDown(() => disconnected.close(force: true));
      final cancelled = send(disconnected, 'google/review-model').then<void>(
        (_) => fail('Cancelled client received a response'),
        onError: (Object _) {},
      );
      await waitFor(inGraph(strings.routeAwaiting));
      disconnected.close(force: true);
      await cancelled;
      await waitFor(inGraph(strings.routeCancelled));
    }
    expect(inGraph('deepseek'), findsOneWidget);
    expect(inGraph('google'), findsOneWidget);
    expect(antigravityIcons, findsNWidgets(2));
    await tester.tap(inGraph('deepseek'));
    await tester.pumpAndSettle();
    expect(antigravityIcons, findsOneWidget);
    expect(inGraph('openai'), findsOneWidget);
    expect(inGraph('google'), findsNothing);
    await tester.tap(inGraph('deepseek'));
    await tester.pumpAndSettle();
    expect(inGraph('google'), findsOneWidget);
    final recent = find.text(strings.recentAttempts(4));
    final routeScroll = Scrollable.of(tester.element(graph));
    await tester.scrollUntilVisible(
      recent,
      160,
      scrollable: find.byWidget(routeScroll.widget),
    );
    expect(recent.hitTestable(), findsOneWidget);
    await gatewayAction(strings.stop);
    await waitFor(find.text(strings.stopped));
    expect(tester.takeException(), isNull);
  });
}
