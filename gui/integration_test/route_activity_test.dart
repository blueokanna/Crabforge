import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:ui' as ui;

import 'package:crabforge/l10n/app_localizations.dart';
import 'package:crabforge/main.dart';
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
    final abortUpstream = Completer<void>();
    upstream.listen((request) async {
      await request.drain<void>();
      if (request.uri.path.startsWith('/busy/')) {
        request.response.statusCode = HttpStatus.serviceUnavailable;
      } else if (request.uri.path.startsWith('/cancel/')) {
        await abortUpstream.future;
      } else {
        await release.future;
        request.response.headers.contentType = ContentType.json;
        request.response.write(
          '{"choices":[{"message":{"role":"assistant","content":"Ready"}}]}',
        );
      }
      await request.response.close();
    });
    addTearDown(() async {
      if (!release.isCompleted) release.complete();
      if (!abortUpstream.isCompleted) abortUpstream.complete();
      await native.setRunning(on_: false);
      await upstream.close(force: true);
    });
    await home.create(recursive: true);
    await File('${home.path}/settings.json').writeAsString(
      jsonEncode({
        'listen': '127.0.0.1:0',
        'providers': [
          for (final (id, path) in [
            ('openai', 'busy'),
            ('deepseek', 'ready'),
            ('google', 'cancel'),
          ])
            {
              'id': id,
              'models': ['review-model'],
              'endpoints': {'chat': 'http://127.0.0.1:${upstream.port}/$path'},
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

    await waitFor(find.text(strings.addProvider));
    Future<void> gatewayAction(String label) async {
      await tester.tap(find.byKey(const ValueKey('gateway-menu')));
      await tester.pumpAndSettle();
      await tester.tap(find.widgetWithText(MenuItemButton, label));
      await tester.pumpAndSettle();
    }

    await gatewayAction(strings.start);
    await tester.tap(
      find.widgetWithText(NavigationDrawerDestination, strings.gateway),
    );
    await tester.pumpAndSettle();
    await waitFor(find.text(strings.running));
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
          'messages': [
            {'role': 'user', 'content': 'Review the latest changes.'},
          ],
        }),
      );
      return request.close();
    }

    final client = HttpClient();
    addTearDown(() => client.close(force: true));
    final routed = send(client, 'group/review');
    routed.ignore();
    await tester.tap(
      find.widgetWithText(NavigationDrawerDestination, strings.routes),
    );
    final graph = find.byType(RouteActivity);
    Finder inGraph(String text) =>
        find.descendant(of: graph, matching: find.text(text));
    await waitFor(inGraph(strings.routeAwaiting));
    expect(inGraph('503 Service Unavailable'), findsOneWidget);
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

    tester.view.physicalSize = const Size(1280, 880);
    await tester.pumpAndSettle();
    release.complete();
    final response = await routed.timeout(const Duration(seconds: 15));
    expect(response.statusCode, HttpStatus.ok);
    await response.drain<void>().timeout(const Duration(seconds: 15));
    await waitFor(inGraph('200 OK'));
    expect(antigravityIcons, findsOneWidget);
    expect(find.byType(SnackBar), findsNothing);

    dispatcher.localesTestValue = [const Locale('zh')];
    await tester.pumpAndSettle();
    await screenshot('routes-zh');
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
    expect(find.text(strings.recentAttempts(4)), findsOneWidget);
    expect(inGraph('deepseek'), findsOneWidget);
    expect(inGraph('google'), findsOneWidget);
    expect(antigravityIcons, findsOneWidget);
    await gatewayAction(strings.stop);
    await waitFor(find.text(strings.stopped));
    expect(tester.takeException(), isNull);
  });
}
