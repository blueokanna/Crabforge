import 'dart:convert';
import 'dart:io';

import 'package:crabforge/l10n/app_localizations.dart';
import 'package:crabforge/main.dart';
import 'package:crabforge/src/rust/api.dart' as native;
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';

import 'desktop_widgets.dart';

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();
  testDesktopWidgets('Local sessions and scoped user instructions', (
    tester,
  ) async {
    final home = Directory(Platform.environment['CRABFORGE_HOME'] ?? '');
    final claude = Directory('${home.path}/claude');
    final codex = Directory('${home.path}/codex');
    if (!home.uri.pathSegments.any(
          (s) => s.startsWith('crabforge-gui-test-'),
        ) ||
        Directory(Platform.environment['CLAUDE_CONFIG_DIR'] ?? '').uri !=
            claude.uri ||
        Directory(Platform.environment['CODEX_HOME'] ?? '').uri != codex.uri) {
      throw StateError('Use a fresh test home with isolated native profiles');
    }
    final instructions = File('${codex.path}/AGENTS.override.md');
    final requests = <Map<String, dynamic>>[];
    late final HttpServer upstream;
    await tester.runAsync(() async {
      upstream = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
      upstream.listen((request) async {
        requests.add(jsonDecode(await utf8.decoder.bind(request).join()));
        request.response.headers.contentType = ContentType.json;
        request.response.write(
          jsonEncode({
            'choices': [
              {
                'message': {
                  'content': jsonEncode([
                    {
                      'text': 'Use a narrow fixture window.',
                      'kind': 'preference',
                      'scope': 'global',
                      'why': 'The fixture specifies a narrow test.',
                      'quote': 'Codex session fixture',
                    },
                  ]),
                },
              },
            ],
          }),
        );
        await request.response.close();
      });
    });
    addTearDown(() => upstream.close(force: true));
    instructions.parent.createSync(recursive: true);
    instructions.writeAsStringSync('# Existing user instructions\r\n');
    final claudeLog = File('${claude.path}/projects/fixture/session.jsonl');
    claudeLog.parent.createSync(recursive: true);
    claudeLog.writeAsStringSync(
      '${jsonEncode({
        'type': 'user',
        'sessionId': 'claude-fixture-id',
        'cwd': home.path,
        'message': {'content': 'Claude session fixture'},
      })}\n',
    );
    final codexLog = File(
      '${codex.path}/sessions/2026/11/rollout-fixture.jsonl',
    );
    codexLog.parent.createSync(recursive: true);
    codexLog.writeAsStringSync(
      '${jsonEncode({
        'type': 'session_meta',
        'payload': {'id': 'codex-fixture-id', 'cwd': home.path},
      })}\n${jsonEncode({
        'type': 'event_msg',
        'payload': {'type': 'user_message', 'message': 'Codex session fixture'},
      })}\n',
    );
    final piLog = File('${home.path}/agents/pi/sessions/--fixture--/pi.jsonl');
    piLog.parent.createSync(recursive: true);
    piLog.writeAsStringSync(
      '${jsonEncode({'type': 'session', 'version': 3, 'id': 'pi-fixture-id', 'cwd': home.path})}\n${jsonEncode({
        'type': 'message',
        'id': 'user-entry',
        'parentId': null,
        'message': {'role': 'user', 'content': 'Pi session fixture'},
      })}\n',
    );
    File('${home.path}/settings.json').writeAsStringSync(
      jsonEncode({
        'listen': '127.0.0.1:0',
        'providers': [
          {
            'id': 'fixture',
            'models': ['m'],
            'endpoints': {'chat': 'http://127.0.0.1:${upstream.port}/v1'},
          },
        ],
      }),
    );
    tester.binding.platformDispatcher.localesTestValue = [const Locale('en')];
    addTearDown(tester.binding.platformDispatcher.clearLocalesTestValue);
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(560, 800);
    await tester.pumpWidget(const CrabforgeApp());

    Future<void> waitFor(Finder target) async {
      final loading = find.byType(CircularProgressIndicator);
      final deadline = DateTime.now().add(const Duration(seconds: 10));
      await tester.pump();
      while ((target.evaluate().isEmpty || loading.evaluate().isNotEmpty) &&
          DateTime.now().isBefore(deadline)) {
        await tester.pump(const Duration(milliseconds: 50));
      }
      expect(target, findsOneWidget);
      expect(loading, findsNothing);
      await tester.pumpAndSettle(
        const Duration(milliseconds: 50),
        EnginePhase.sendSemanticsUpdate,
        const Duration(seconds: 5),
      );
    }

    final menu = find.byKey(const ValueKey('gateway-menu'));
    await waitFor(menu);
    final strings = lookupAppLocalizations(const Locale('en'));
    await tester.tap(menu);
    await tester.pumpAndSettle();
    await tester.tap(find.widgetWithText(MenuItemButton, strings.clients));
    final sessions = find.widgetWithText(TextButton, strings.agentSessions);
    await waitFor(sessions);
    await Scrollable.ensureVisible(tester.element(sessions), alignment: 0.5);
    await tester.pumpAndSettle();
    await tester.tap(sessions.hitTestable());
    final claudeTitle = find.text('Claude session fixture');
    final codexTitle = find.text('Codex session fixture');
    final piTitle = find.text('Pi session fixture');
    await waitFor(codexTitle);
    expect(claudeTitle, findsOneWidget);
    expect(piTitle, findsOneWidget);
    final library = find.byType(Dialog);
    await tester.tap(
      find.descendant(of: library, matching: find.byTooltip('Grid view')),
    );
    await tester.pumpAndSettle();
    expect(
      find.descendant(of: library, matching: find.byType(GridView)),
      findsOneWidget,
    );
    final filter = find.byType(DropdownButton<String>);
    await tester.tap(filter);
    await tester.pumpAndSettle();
    final piFilter = find.descendant(
      of: find.byType(DropdownMenuItem<String>),
      matching: find.text('Pi'),
    );
    await tester.tap(piFilter.hitTestable());
    await waitFor(piTitle);
    expect(tester.widget<DropdownButton<String>>(filter).value, 'pi');
    expect(codexTitle, findsNothing);
    await tester.tap(piTitle);
    await waitFor(find.text('pi-fixture-id'));
    await tester.tap(find.text(strings.distillTitle));
    await waitFor(find.text(strings.distillPreview));
    expect(
      find.descendant(
        of: find.byType(AlertDialog),
        matching: find.text('Pi session fixture'),
      ),
      findsOneWidget,
    );
    expect(requests, isEmpty);
    await tester.tap(find.text(strings.cancel));
    await tester.pumpAndSettle();
    await tester.tap(filter);
    await tester.pumpAndSettle();
    final codexFilter = find.descendant(
      of: find.byType(DropdownMenuItem<String>),
      matching: find.text('Codex'),
    );
    await tester.tap(codexFilter.hitTestable());
    await waitFor(codexTitle);
    expect(tester.widget<DropdownButton<String>>(filter).value, 'codex');
    expect(claudeTitle, findsNothing);
    await tester.tap(codexTitle);
    await waitFor(find.text('codex-fixture-id'));
    expect(find.text(strings.sessionProfileFolder), findsOneWidget);
    expect(find.text(Platform.environment['CODEX_HOME']!), findsOneWidget);
    await tester.tap(find.text(strings.distillTitle));
    final model = find.widgetWithText(OutlinedButton, strings.models);
    await waitFor(model);
    final send = find.widgetWithText(FilledButton, strings.distillSend);
    expect(tester.widget<FilledButton>(send).onPressed, isNull);
    expect(requests, isEmpty);
    await tester.tap(model);
    await tester.pumpAndSettle();
    await tester.tap(find.text('fixture/m').last);
    await tester.pumpAndSettle();
    await tester.tap(send);
    final candidate = find.text('Use a narrow fixture window.');
    await waitFor(candidate);
    expect(requests, hasLength(1));
    expect(jsonDecode(requests.single['messages'][1]['content']), [
      'Codex session fixture',
    ]);
    expect(
      await tester.runAsync(() => native.agentMemoryDigest(agent: 'codex')),
      isNot(contains('Use a narrow fixture window.')),
    );
    await tester.tap(candidate);
    final evidence = find.text(strings.memorySourceQuote);
    await waitFor(evidence);
    expect(
      find.descendant(
        of: find.byType(AlertDialog),
        matching: find.text('Codex session fixture'),
      ),
      findsOneWidget,
    );
    final state = find.widgetWithText(
      DropdownButtonFormField<String>,
      strings.memoryStateLabel,
    );
    await tester.ensureVisible(state);
    await tester.tap(state);
    await tester.pumpAndSettle();
    await tester.tap(find.text(strings.memoryState('active')).last);
    await tester.pumpAndSettle();
    await tester.tap(find.widgetWithText(FilledButton, strings.save));
    await waitFor(find.text(strings.noMemoriesFound));
    expect(
      await tester.runAsync(() => native.agentMemoryDigest(agent: 'codex')),
      contains('Use a narrow fixture window.'),
    );
    // The current filter is still candidate. The last page disappears when
    // its one remaining note is archived, even with a draft in the search box.
    for (var index = 0; index <= 100; index++) {
      final id = index.toString().padLeft(3, '0');
      File('${home.path}/memory/page-$id.md').writeAsStringSync(
        '---\nstatus: candidate\nupdated: 2026-11-10T00:00:00Z\n'
        'why: ${'Evidence ' * 150}\n---\n\nLibrary note $id\n',
      );
    }
    final search = find.widgetWithText(TextField, strings.searchMemories);
    final submit = find.byTooltip(strings.searchMemories);
    await tester.enterText(search, 'Library');
    await tester.tap(submit);
    await waitFor(find.text('1–50 / 101'));
    final next = find.byTooltip(
      MaterialLocalizations.of(tester.element(search)).nextPageTooltip,
    );
    await tester.enterText(search, 'unsubmitted');
    await tester.tap(next);
    await waitFor(find.text('51–100 / 101'));
    await tester.tap(next);
    await waitFor(find.text('101–101 / 101'));
    await tester.tap(find.text('Library note 100'));
    await waitFor(state);
    await tester.ensureVisible(state);
    await tester.tap(state);
    await tester.pumpAndSettle();
    await tester.tap(find.text(strings.memoryState('archived')).last);
    await tester.pumpAndSettle();
    await tester.tap(find.widgetWithText(FilledButton, strings.save));
    await waitFor(find.text('51–100 / 100'));
    expect(find.text('unsubmitted'), findsOneWidget);
    await tester.tap(submit);
    await waitFor(find.text(strings.noMemoriesFound));
    await tester.tap(find.text('Close').last);
    await tester.pumpAndSettle();
    // A saved report from before schedule revisions should open the candidate
    // filter directly, without sending another message to the model.
    final now = DateTime.now().toUtc();
    File('${home.path}/memory-distillation.json').writeAsStringSync(
      jsonEncode({
        'options': {
          'model': 'fixture/m',
          'days': 7,
          'enabled_at': now.toIso8601String(),
        },
        'last': {
          'model': 'fixture/m',
          'started': now.millisecondsSinceEpoch ~/ 1000,
          'finished': now.millisecondsSinceEpoch ~/ 1000,
          'attempted': 3,
          'read': 2,
          'proposed': 1,
          'unreadable': 4,
          'error': null,
        },
        'done': {},
      }),
    );
    await tester.tap(find.text(strings.automaticDistillation).hitTestable());
    final review = find.text(strings.reviewMemoryCandidates);
    await waitFor(review);
    expect(
      find.text(strings.distillationSummary('3', '2', '1')),
      findsOneWidget,
    );
    expect(find.text(strings.unreadableSessions(4)), findsOneWidget);
    await tester.ensureVisible(review);
    await tester.pumpAndSettle();
    await tester.tap(review);
    await waitFor(find.text('1–50 / 100'));
    expect(requests, hasLength(1));
    await tester.tap(find.text('Close').last);
    await tester.pumpAndSettle();
    await tester.tap(
      find.descendant(
        of: find.byType(AlertDialog),
        matching: find.text('Close'),
      ),
    );
    await tester.pumpAndSettle();
    await tester.tap(find.text('Close'));
    await tester.pumpAndSettle();

    await tester.runAsync(() async {
      for (final (scope, text) in [
        ('global', 'Global test memory.'),
        ('agent:codex', 'Codex test memory.'),
        ('agent:claude', 'Claude test memory.'),
        ('project:fixture', 'Project test memory.'),
      ]) {
        await native.saveMemory(
          changes: jsonEncode({'scope': scope, 'text': text}),
        );
      }
    });
    tester
        .widget<DropdownMenu<String>>(find.byType(DropdownMenu<String>))
        .onSelected!('codex');
    final userInstructions = find.widgetWithText(
      OutlinedButton,
      strings.agentInstructions,
    );
    await waitFor(userInstructions);
    await Scrollable.ensureVisible(
      tester.element(userInstructions),
      alignment: 0.45,
    );
    await tester.pumpAndSettle();
    expect(userInstructions.hitTestable(), findsOneWidget);
    await tester.tap(userInstructions);
    final memory = find.text(strings.agentMemoryDigest).hitTestable();
    await waitFor(memory);
    await tester.tap(memory);
    final publish = find.text('Publish digest');
    await waitFor(publish);
    expect(find.textContaining('Global test memory.'), findsOneWidget);
    expect(find.textContaining('Codex test memory.'), findsOneWidget);
    expect(find.textContaining('Claude test memory.'), findsNothing);
    expect(find.textContaining('Project test memory.'), findsNothing);
    await tester.tap(publish);
    final restore = find.text('Restore previous version');
    await waitFor(restore);
    expect(
      instructions.readAsStringSync(),
      startsWith('# Existing user instructions\r\n'),
    );
    expect(
      instructions.readAsStringSync(),
      contains('- Codex test memory.\r\n'),
    );
    await tester.tap(restore);
    await tester.pumpAndSettle();
    await tester.tap(
      find.widgetWithText(FilledButton, 'Restore previous version'),
    );
    final deadline = DateTime.now().add(const Duration(seconds: 10));
    while (restore.evaluate().isNotEmpty && DateTime.now().isBefore(deadline)) {
      await tester.pump(const Duration(milliseconds: 50));
    }
    expect(restore, findsNothing);
    expect(instructions.readAsStringSync(), '# Existing user instructions\r\n');
  });
}
