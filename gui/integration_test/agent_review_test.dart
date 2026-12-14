import 'dart:convert';
import 'dart:io';
import 'dart:ui' as ui;

import 'package:crabforge/agent_review.dart';
import 'package:crabforge/l10n/app_localizations.dart';
import 'package:crabforge/main.dart';
import 'package:crabforge/src/rust/api.dart' as native;
import 'package:material_ui/material_ui.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';

import 'desktop_widgets.dart';

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();
  testDesktopWidgets('Manual review survives closing the local agent', (
    tester,
  ) async {
    final home = Directory(Platform.environment['CRABFORGE_HOME'] ?? '');
    if (!home.isAbsolute ||
        !home.uri.pathSegments.any(
          (s) => s.startsWith('crabforge-gui-test-'),
        ) ||
        (await home.exists() && !await home.list().isEmpty)) {
      throw StateError('Use an empty, isolated crabforge-gui-test-* directory');
    }
    final upstream = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
    final submissions = <Map<String, dynamic>>[];
    upstream.listen((request) async {
      final body = await utf8.decoder.bind(request).join();
      submissions.add(jsonDecode(body) as Map<String, dynamic>);
      request.response.headers.contentType = ContentType.json;
      if (submissions.length == 1) {
        request.response.statusCode = 503;
        request.response.write('{"error":{"message":"Busy"}}');
      } else {
        request.response.write(
          jsonEncode({
            'choices': [
              {
                'message': {
                  'role': 'assistant',
                  'content': 'Review integrated',
                },
                'finish_reason': 'stop',
              },
            ],
          }),
        );
      }
      await request.response.close();
    });
    addTearDown(() async {
      await native.setRunning(on_: false);
      await upstream.close(force: true);
    });
    await home.create(recursive: true);
    await File('${home.path}/settings.json').writeAsString(
      jsonEncode({
        'listen': '127.0.0.1:0',
        'providers': [
          {
            'id': 'local',
            'models': ['review-model'],
            'endpoints': {'chat': 'http://127.0.0.1:${upstream.port}/v1'},
          },
        ],
      }),
    );
    final dispatcher = tester.binding.platformDispatcher;
    addTearDown(dispatcher.clearLocalesTestValue);
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(1280, 940);
    dispatcher.localesTestValue = [const Locale('en')];
    final s = lookupAppLocalizations(const Locale('en'));
    final capture = GlobalKey();
    await tester.pumpWidget(
      RepaintBoundary(key: capture, child: const CrabforgeApp()),
    );
    Future<void> waitFor(Finder target) async {
      final deadline = DateTime.now().add(const Duration(seconds: 18));
      while (target.evaluate().isEmpty && DateTime.now().isBefore(deadline)) {
        await tester.pump(const Duration(milliseconds: 60));
      }
      expect(target, findsWidgets);
      await tester.pumpAndSettle();
    }

    Future<void> tap(Finder finder) async {
      await waitFor(finder);
      await tester.ensureVisible(finder.first);
      await tester.pumpAndSettle();
      await tester.tap(finder.first);
      await tester.pumpAndSettle();
    }

    Future<void> open() async {
      await tap(find.text(s.localAgent));
      await tap(find.text(s.localAgentBegin));
      await tap(find.text(s.agentReview));
      await waitFor(find.byType(AgentReview));
    }

    final fields = find.descendant(
      of: find.byType(AgentReview),
      matching: find.byType(TextField),
    );
    await open();
    await tester.enterText(fields.at(0), 'Check cancellation during a retry.');
    await tester.enterText(
      fields.at(1),
      'Cookie: sid=fixture-secret\nlet reply = client.send(request).await?;',
    );
    await tester.enterText(
      fields.at(3),
      'List the failure modes and a test for each.',
    );
    await tap(find.text(s.memorySyncPreview));
    await waitFor(find.text(s.agentReviewCopy));
    final preview = tester
        .widget<SelectableText>(
          find.descendant(
            of: find.byType(AgentReview),
            matching: find.byType(SelectableText),
          ),
        )
        .data!;
    expect(preview, contains('[REDACTED]'));
    expect(preview, isNot(contains('fixture-secret')));
    expect(submissions, isEmpty);
    final captures = Platform.environment['CRABFORGE_LAYOUT_CAPTURES'];
    if (captures != null) {
      for (final code in ['zh', 'en']) {
        dispatcher.localesTestValue = [Locale(code)];
        await tester.pumpAndSettle();
        final image =
            await (capture.currentContext!.findRenderObject()!
                    as RenderRepaintBoundary)
                .toImage();
        try {
          final png = (await image.toByteData(format: ui.ImageByteFormat.png))!;
          final file = File('$captures/review-$code.png');
          await file.parent.create(recursive: true);
          await file.writeAsBytes(
            png.buffer.asUint8List(png.offsetInBytes, png.lengthInBytes),
          );
        } finally {
          image.dispose();
        }
      }
    }
    await tap(find.text(s.agentReviewPause));
    await tap(find.byTooltip(s.localAgentClose));
    await open();
    await waitFor(find.text(preview));
    expect(submissions, isEmpty);
    await tester.enterText(fields.first, 'Keep the previous tool result.');
    await tap(find.text(s.agentReviewImport));
    await waitFor(find.text(s.agentReviewResume));
    expect(submissions, hasLength(1));
    await tap(find.text(s.agentReviewResume));
    await waitFor(find.text('Review integrated'));
    expect(submissions, hasLength(2));
    expect(submissions[0], submissions[1]);
    expect(submissions.first.containsKey('tools'), isFalse);
    expect(jsonEncode(submissions), isNot(contains('fixture-secret')));
    expect(await Directory('${home.path}/web-profiles').exists(), isFalse);
    await tap(find.byTooltip(s.localAgentClose));
  });
}
