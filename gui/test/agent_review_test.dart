import 'dart:async';
import 'dart:convert';

import 'package:crabforge/agent_review.dart';
import 'package:crabforge/l10n/app_localizations.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  final strings = lookupAppLocalizations(const Locale('en'));
  const draft = {'review_id': 'abc', 'text': 'safe brief', 'finish': 'review'};

  Future<void> showReview(
    WidgetTester tester, {
    required Future<String?> Function(String) ask,
    Map<String, dynamic>? initial,
    VoidCallback? cancel,
  }) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(530, 520);
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    await tester.pumpWidget(
      MaterialApp(
        locale: const Locale('en'),
        localizationsDelegates: AppLocalizations.localizationsDelegates,
        supportedLocales: AppLocalizations.supportedLocales,
        home: Builder(
          builder: (context) => Scaffold(
            body: TextButton(
              onPressed: () => showDialog<Map<String, dynamic>>(
                context: context,
                builder: (_) => AgentReview(
                  model: 'local/model',
                  ask: ask,
                  cancel: cancel ?? () {},
                  initial: initial,
                ),
              ),
              child: const Text('Open'),
            ),
          ),
        ),
      ),
    );
    await tester.tap(find.text('Open'));
    await tester.pumpAndSettle();
  }

  testWidgets('Only the reviewed preview reaches the clipboard on demand', (
    tester,
  ) async {
    final commands = <String>[];
    final clipboard = <String>[];
    final messenger = tester.binding.defaultBinaryMessenger;
    messenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
      if (call.method == 'Clipboard.setData') {
        clipboard.add(call.arguments['text'] as String);
      }
      return null;
    });
    addTearDown(
      () => messenger.setMockMethodCallHandler(SystemChannels.platform, null),
    );
    await showReview(
      tester,
      ask: (command) async {
        commands.add(command);
        return jsonEncode(draft);
      },
    );
    await tester.enterText(find.byType(TextField).at(0), 'Goal');
    await tester.enterText(find.byType(TextField).at(1), 'unfiltered');
    await tester.pumpAndSettle();
    await tester.tap(find.text(strings.memorySyncPreview));
    await tester.pumpAndSettle();
    expect(jsonDecode(commands.single.substring('/review '.length)), {
      'goal': 'Goal',
      'excerpts': ['unfiltered'],
    });
    expect(find.text('unfiltered'), findsNothing);
    expect(clipboard, isEmpty);
    final copy = find.text(strings.agentReviewCopy);
    await tester.ensureVisible(copy);
    await tester.pumpAndSettle();
    await tester.tap(copy);
    await tester.pumpAndSettle();
    expect(clipboard, ['safe brief']);
    await tester.tap(find.text(strings.agentReviewPause));
    await tester.pumpAndSettle();
    expect(find.byType(AgentReview), findsNothing);
    expect(commands, hasLength(1));
  });

  testWidgets('Cancellation resumes the saved reply without importing twice', (
    tester,
  ) async {
    final pending = Completer<String?>();
    final commands = <String>[];
    await showReview(
      tester,
      initial: draft,
      cancel: () => pending.complete(null),
      ask: (command) async {
        commands.add(command);
        if (command.startsWith('/reply ')) return pending.future;
        if (command == '/review') {
          return jsonEncode({...draft, 'finish': 'paused'});
        }
        return jsonEncode({'finish': 'stop', 'text': 'done', 'tools': []});
      },
    );
    await tester.enterText(find.byType(TextField), 'line 1\nline 2');
    await tester.pumpAndSettle();
    await tester.tap(find.text(strings.agentReviewImport));
    await tester.pump();
    await tester.tap(find.text(strings.localAgentStop));
    await tester.pumpAndSettle();
    expect(find.byType(TextField), findsNothing);
    await tester.tap(find.text(strings.agentReviewResume));
    await tester.pumpAndSettle();
    expect(commands, ['/reply abc line 1\nline 2', '/review', '/resume abc']);
    expect(find.byType(AgentReview), findsNothing);
  });
}
