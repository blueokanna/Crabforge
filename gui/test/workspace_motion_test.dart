import 'package:crabforge/l10n/app_localizations.dart';
import 'package:crabforge/route_activity.dart';
import 'package:crabforge/workspace.dart';
import 'package:crabforge/workspace_motion.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  for (final hz in [60, 165]) {
    testWidgets('Motion uses every supplied $hz Hz frame until idle', (
      tester,
    ) async {
      late MotionClock clock;
      await tester.pumpWidget(
        WorkspaceMotion(
          child: Builder(
            builder: (context) {
              clock = WorkspaceMotion.of(context);
              return const SizedBox();
            },
          ),
        ),
      );
      final observed = <Duration>[];
      void onFrame() => observed.add(clock.time);
      clock.addListener(onFrame);
      final frame = Duration(microseconds: (1000000 / hz).round());
      for (var i = 0; i <= hz; i++) {
        await tester.pump(frame);
      }
      expect(observed, hasLength(hz + 1));
      expect(observed.last - observed.first, frame * hz);
      clock.removeListener(onFrame);
      await tester.pump(frame);
      expect(tester.binding.transientCallbackCount, 0);
    });
  }

  testWidgets('Interrupted page switches retain their transform', (
    tester,
  ) async {
    final page = ValueNotifier(0);
    addTearDown(page.dispose);
    await tester.pumpWidget(
      MaterialApp(
        home: WorkspaceMotion(
          child: ValueListenableBuilder<int>(
            valueListenable: page,
            builder: (context, value, _) => WorkspacePageTransition(
              page: value,
              child: Align(alignment: Alignment.topLeft, child: Text('$value')),
            ),
          ),
        ),
      ),
    );
    page.value = 1;
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 60));
    final position = tester.getTopLeft(find.text('1'));
    expect(position.dy, greaterThan(0));
    page.value = 0;
    await tester.pump();
    expect(tester.getTopLeft(find.text('0')), position);
    await tester.pumpAndSettle();
    expect(tester.getTopLeft(find.text('0')), Offset.zero);
    expect(tester.binding.transientCallbackCount, 0);
  });

  testWidgets(
    'Route travel settles with no idle frames and respects reduced motion',
    (tester) async {
      final reduced = ValueNotifier(false);
      final attempt = RouteAttempt({
        'id': 1,
        'agent': 'claude',
        'at': 0,
        'status': 0,
        'model': 'test-model',
        'provider': 'openai',
      });
      addTearDown(reduced.dispose);
      await tester.pumpWidget(
        MaterialApp(
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          supportedLocales: AppLocalizations.supportedLocales,
          home: WorkspaceMotion(
            child: ValueListenableBuilder<bool>(
              valueListenable: reduced,
              builder: (context, value, child) => MediaQuery(
                data: MediaQuery.of(context).copyWith(disableAnimations: value),
                child: child!,
              ),
              child: Align(
                alignment: Alignment.topCenter,
                child: RouteActivity(
                  attempts: [attempt],
                  clients: const {'claude': 'Claude Code'},
                  selected: null,
                  onSelected: (_) {},
                ),
              ),
            ),
          ),
        ),
      );
      await tester.pump();
      expect(tester.binding.transientCallbackCount, greaterThan(0));
      await tester.pump(const Duration(milliseconds: 1250));
      await tester.pumpAndSettle();
      expect(tester.binding.transientCallbackCount, 0);
      expect(find.text('openai'), findsOneWidget);
      reduced.value = true;
      await tester.pumpAndSettle();
      expect(tester.binding.transientCallbackCount, 0);
      reduced.value = false;
      await tester.pump();
      expect(tester.binding.transientCallbackCount, greaterThan(0));
      reduced.value = true;
      await tester.pump();
      expect(tester.binding.transientCallbackCount, 0);
      expect(tester.takeException(), isNull);
    },
  );
}
