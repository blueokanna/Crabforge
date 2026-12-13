import 'package:crabforge/l10n/app_localizations.dart';
import 'package:crabforge/route_activity.dart';
import 'package:crabforge/workspace_motion.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  testWidgets(
    'Search and page counts include attempts without reported tokens',
    (tester) async {
      final rows = [
        for (var i = 0; i < 3; i++)
          RouteAttempt({
            'id': i,
            'at': 0,
            'model': 'group/test',
            'provider': 'work',
            'session': 'page',
            'status': 200,
            if (i == 0) 'web_searches': 2,
            if (i == 1) ...{
              'web_searches': 1,
              'page_reads': 4,
              'tokens': {'input': 10},
            },
          }),
      ];
      await tester.pumpWidget(
        MaterialApp(
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          home: Scaffold(body: RouteUsageSummary(attempts: rows)),
        ),
      );
      expect(find.text('Web searches 3'), findsOneWidget);
      expect(find.text('Pages read 4'), findsOneWidget);
      await tester.tap(find.text('Usage breakdown (2)'));
      await tester.pumpAndSettle();
      expect(find.text('Web searches 3'), findsNWidgets(2));
      expect(find.text('Pages read 4'), findsNWidgets(2));
      expect(find.text('Input 10'), findsNWidgets(2));
    },
  );

  testWidgets(
    'Credit-only attempts keep provider units separate and show explicit zero',
    (tester) async {
      final attempts = [
        for (final (index, row) in [
          ('north', 0.01),
          ('south', 0),
          ('north', 0.02),
        ].indexed)
          RouteAttempt({
            'id': index + 1,
            'model': 'group/test',
            'provider': row.$1,
            'upstream_model': 'm',
            'at': 0,
            'status': 200,
            'credits': row.$2,
          }),
      ];
      await tester.pumpWidget(
        MaterialApp(
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          home: Scaffold(body: RouteUsageSummary(attempts: attempts)),
        ),
      );
      expect(find.text('Credits used · north 0.03'), findsOneWidget);
      expect(find.text('Credits used · south 0'), findsOneWidget);
      expect(find.textContaining('Input '), findsNothing);
      await tester.tap(find.text('Usage breakdown (3)'));
      await tester.pumpAndSettle();
      expect(find.text('Credits used · south 0'), findsNWidgets(2));
    },
  );

  testWidgets(
    'Stream cards report completion, timing and late failure at desktop and phone widths',
    (tester) async {
      addTearDown(() => tester.binding.setSurfaceSize(null));
      final attempt = ValueNotifier(
        RouteAttempt({
          'id': 1,
          'model': 'group/g',
          'provider': 'relay',
          'upstream_model': 'm',
          'account': 'office',
          'status': 200,
          'reason': 'OK',
          'at': 0,
          'finished': false,
        }),
      );
      addTearDown(attempt.dispose);
      await tester.binding.setSurfaceSize(const Size(1140, 680));
      await tester.pumpWidget(
        MaterialApp(
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          home: WorkspaceMotion(
            child: Scaffold(
              body: ValueListenableBuilder<RouteAttempt>(
                valueListenable: attempt,
                builder: (_, row, _) => RouteActivity(
                  attempts: [row],
                  clients: const {},
                  selected: null,
                  onSelected: (_) {},
                ),
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();
      expect(find.text('Receiving response'), findsOneWidget);
      expect(find.text('200 OK'), findsNothing);
      expect(find.text('m · office'), findsOneWidget);
      attempt.value = RouteAttempt({
        'id': 1,
        'model': 'group/g',
        'provider': 'relay',
        'status': 200,
        'reason': 'OK',
        'at': 0,
        'finished': true,
        'first_token_ms': 120,
        'elapsed_ms': 1800,
        'tokens_per_second': 47.52,
      });
      await tester.pumpAndSettle();
      expect(find.text('200 OK'), findsOneWidget);
      expect(find.textContaining('First token'), findsOneWidget);
      expect(find.text('47.5 tok/s'), findsOneWidget);
      await tester.binding.setSurfaceSize(const Size(340, 640));
      attempt.value = RouteAttempt({
        'id': 2,
        'model': 'group/g',
        'provider': 'relay',
        'status': 200,
        'reason': 'OK',
        'at': 0,
        'finished': true,
        'body_error': 'incomplete',
      });
      await tester.pumpAndSettle();
      expect(find.text('200 OK'), findsNothing);
      expect(find.textContaining('200 · '), findsOneWidget);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'Same session and name on distinct gateway keys remain separate',
    (tester) async {
      final attempts = [
        for (final (i, key) in ['first', 'second', 'first'].indexed)
          RouteAttempt({
            'id': i + 1,
            'agent': 'codex',
            'session': 'review',
            'gateway_key_id': key,
            'gateway_key': i == 0 ? 'Old label' : 'Studio',
            'at': 0,
            'status': 200,
            'provider': 'relay',
            'model': 'm',
            'tokens': {'input': 10},
          }),
      ];
      expect(attempts.last.matches('studio'), isTrue);
      await tester.pumpWidget(
        MaterialApp(
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          home: Scaffold(body: RouteUsageSummary(attempts: attempts)),
        ),
      );
      await tester.tap(find.text('Usage breakdown (3)'));
      await tester.pumpAndSettle();
      expect(find.text('Studio · codex · Session review'), findsNWidgets(2));
      await tester.tap(find.text('By session'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Gateway keys').last);
      await tester.pumpAndSettle();
      expect(find.text('Studio · first'), findsOneWidget);
      expect(find.text('Studio · second'), findsOneWidget);
      expect(find.text('Input 20'), findsOneWidget);
      expect(find.text('Input 10'), findsOneWidget);
    },
  );

  testWidgets(
    'Usage groups one session across two accounts, preserving partial prices',
    (tester) async {
      final attempts = [
        for (final (id, account) in ['work', 'home'].indexed)
          RouteAttempt({
            'id': id + 1,
            'session': 'review',
            'agent': 'codex',
            'model': 'group/test',
            'provider': 'relay',
            'upstream_model': id == 0 ? 'vendor/m-v2' : 'm',
            'usage_model': 'm',
            'account': account,
            'at': 0,
            'status': 200,
            'context_tokens': 1000,
            'tokens': {
              'input': 100,
              'output': 10,
              'cache_read': id * 50,
              if (id == 0) 'estimated_usd': 0.001,
            },
          }),
        RouteAttempt({
          'id': 3,
          'session': 'failed',
          'model': 'group/test',
          'provider': 'p',
          'at': 0,
          'status': 503,
        }),
      ];
      await tester.pumpWidget(
        MaterialApp(
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          home: Scaffold(body: RouteUsageSummary(attempts: attempts)),
        ),
      );
      expect(find.text('Input 200'), findsOneWidget);
      expect(find.textContaining('25.0%'), findsOneWidget);
      expect(find.textContaining('(1/2) USD 0.001000'), findsOneWidget);
      await tester.tap(find.text('Usage breakdown (2)'));
      await tester.pumpAndSettle();
      expect(find.text('codex · Session review'), findsOneWidget);
      expect(find.textContaining('failed'), findsNothing);
      await tester.tap(find.text('By session'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('By provider and account').last);
      await tester.pumpAndSettle();
      expect(find.text('relay · work'), findsOneWidget);
      expect(find.text('relay · home'), findsOneWidget);
      expect(find.text('Context used 100 / 1000 (10.0%)'), findsNWidgets(2));
      await tester.tap(find.text('By provider and account'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('By model').last);
      await tester.pumpAndSettle();
      expect(find.text('relay/m'), findsOneWidget);
      expect(find.textContaining('(1/2) USD 0.001000'), findsOneWidget);
      expect(find.text('Input 200'), findsNWidgets(2));
    },
  );
}
