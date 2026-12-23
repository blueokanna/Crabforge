import 'package:crabforge/l10n/app_localizations.dart';
import 'package:crabforge/material_symbols.dart';
import 'package:crabforge/route_activity.dart';
import 'package:crabforge/workspace.dart';
import 'package:crabforge/workspace_motion.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

RouteAttempt _attempt(int id, Map<String, dynamic> fields) => RouteAttempt({
  'at': 0,
  'id': id,
  'agent': 'codex',
  'model': 'group/review',
  'provider': 'relay',
  'upstream_model': 'upstream',
  'status': 200,
  'reason': 'OK',
  ...fields,
});

Widget _graph(
  List<RouteAttempt> attempts, {
  Set<int> arrivals = const {},
  ValueChanged<int>? onSelected,
  bool reduced = false,
  double scale = 1,
  Brightness brightness = Brightness.light,
}) => MaterialApp(
  theme: ThemeData(brightness: brightness),
  localizationsDelegates: AppLocalizations.localizationsDelegates,
  home: WorkspaceMotion(
    child: Scaffold(
      body: MediaQuery(
        data: MediaQueryData(
          disableAnimations: reduced,
          textScaler: TextScaler.linear(scale),
        ),
        child: SingleChildScrollView(
          child: RouteActivity(
            attempts: attempts,
            arrivals: arrivals,
            clients: const {'codex': 'Codex'},
            selected: null,
            onSelected: onSelected ?? (_) {},
          ),
        ),
      ),
    ),
  ),
);

final _layer = find.byKey(const ValueKey('route-flights'));

List<Offset> _icons(WidgetTester tester) {
  final painter = tester.widget<CustomPaint>(_layer).painter!;
  final canvas = TestRecordingCanvas();
  final size = tester.getSize(_layer);
  painter.paint(canvas, size);
  return [
    for (final call in canvas.invocations.map((entry) => entry.invocation))
      if (call.memberName == #translate)
        Offset(call.positionalArguments[0], call.positionalArguments[1]) -
            size.center(Offset.zero),
  ];
}

Future<void> _advance(WidgetTester tester, int milliseconds) async {
  while (milliseconds > 0) {
    final step = milliseconds.clamp(1, 16);
    await tester.pump(Duration(milliseconds: step));
    milliseconds -= step;
  }
}

void main() {
  testWidgets('Overview counts request outcomes once at 200% text scale', (
    tester,
  ) async {
    await tester.pumpWidget(
      MaterialApp(
        localizationsDelegates: AppLocalizations.localizationsDelegates,
        home: Scaffold(
          body: Align(
            alignment: Alignment.topLeft,
            child: SizedBox(
              width: 280,
              child: MediaQuery(
                data: const MediaQueryData(textScaler: TextScaler.linear(2)),
                child: SingleChildScrollView(
                  child: RouteOverview(
                    running: true,
                    attempts: [
                      _attempt(1, {'request_id': 1, 'status': 503}),
                      _attempt(2, {'request_id': 1}),
                      _attempt(3, {'request_id': 3, 'finished': false}),
                      _attempt(4, {'request_id': 4, 'status': 502}),
                      _attempt(5, {
                        'request_id': 5,
                        'status': 0,
                        'reason': 'Cancelled',
                        'finished': true,
                      }),
                      _attempt(6, {'request_id': 6, 'body_error': 'cancelled'}),
                    ],
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
    expect(tester.takeException(), isNull);
    for (final (label, value) in [
      ('Requests recorded', 5),
      ('In progress', 1),
      ('Additional attempts', 1),
      ('Failed requests', 1),
    ]) {
      final metric = find.widgetWithText(Card, label).first;
      expect(
        find.descendant(of: metric, matching: find.text('$value')),
        findsOneWidget,
      );
    }
  });

  testWidgets(
    'Slow first paints retain the departure without replaying stale traffic',
    (tester) async {
      await tester.pumpWidget(
        _graph([
          _attempt(1, {'status': 0, 'reason': ''}),
        ]),
      );
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 280));
      await tester.pump(const Duration(milliseconds: 240));
      expect(_icons(tester).single.dx, isNegative);
      await tester.pump(const Duration(seconds: 2));
      expect(_icons(tester), isEmpty);
      expect(tester.binding.transientCallbackCount, 0);
    },
  );

  testWidgets('A request crosses the hub and only returns after completion', (
    tester,
  ) async {
    await tester.pumpWidget(
      _graph([
        _attempt(1, {'status': 0, 'reason': ''}),
      ]),
    );
    await tester.pump();
    await _advance(tester, 200);
    expect(_icons(tester).single.dx, isNegative);
    await _advance(tester, 430);
    expect(_icons(tester).single.dx, isPositive);
    await tester.pumpAndSettle();
    await tester.pumpWidget(
      _graph([
        _attempt(1, {'finished': false}),
      ]),
    );
    await tester.pumpAndSettle();
    expect(_icons(tester), isEmpty);
    expect(find.byIcon(CrabforgeSymbols.checkCircle), findsNothing);
    expect(tester.binding.transientCallbackCount, 0);

    await tester.pumpWidget(_graph([_attempt(1, {})], arrivals: {1}));
    await tester.pump();
    await _advance(tester, 300);
    expect(_icons(tester).single.dx, isPositive);
    await tester.pumpWidget(_graph([_attempt(1, {})]));
    await _advance(tester, 350);
    expect(_icons(tester).single.dx, isNegative);
    expect(find.byIcon(CrabforgeSymbols.checkCircle), findsOneWidget);
    await tester.pumpAndSettle();
    await tester.pumpWidget(_graph([_attempt(1, {})], arrivals: {1}));
    expect(_icons(tester), isEmpty);
    expect(tester.binding.transientCallbackCount, 0);
  });

  testWidgets('The mark tilts with traffic and settles without a hub ring', (
    tester,
  ) async {
    final mark = find.byType(CrabforgeMark);
    final paths = [_attempt(1, {}), _attempt(2, {})];
    await tester.pumpWidget(_graph(paths, arrivals: {1, 2}));
    await tester.pump();
    final origin = tester.getCenter(mark);
    final label = tester.getCenter(find.text('Crabforge'));
    double tilt() => tester.getTopRight(mark).dy - tester.getTopLeft(mark).dy;
    expect(
      find.ancestor(
        of: mark,
        matching: find.byWidgetPredicate(
          (widget) =>
              widget is DecoratedBox &&
              widget.decoration is BoxDecoration &&
              (widget.decoration as BoxDecoration).shape == BoxShape.circle,
        ),
      ),
      findsNothing,
    );

    await _advance(tester, 430);
    final lifted = tester.getCenter(mark);
    expect(lifted.dy, lessThan(origin.dy));
    expect(tilt(), isPositive);
    expect(tester.getCenter(find.text('Crabforge')), label);
    final canvas = TestRecordingCanvas();
    final size = tester.getSize(_layer);
    tester.widget<CustomPaint>(_layer).painter!.paint(canvas, size);
    expect(
      canvas.invocations.where(
        (call) =>
            call.invocation.memberName == #drawCircle &&
            call.invocation.positionalArguments.first ==
                size.center(Offset.zero),
      ),
      isEmpty,
    );

    await _advance(tester, 910);
    expect(tilt(), isNegative);
    expect(tester.getCenter(mark).dy, closeTo(lifted.dy, .1));
    await tester.pumpAndSettle();
    expect(tester.getCenter(mark), origin);
    expect(tilt(), 0);
    expect(tester.binding.transientCallbackCount, 0);
  });

  testWidgets('Filtering out a crossing restores the idle mark immediately', (
    tester,
  ) async {
    final mark = find.byType(CrabforgeMark);
    await tester.pumpWidget(_graph([_attempt(1, {})], arrivals: {1}));
    await tester.pump();
    final origin = tester.getCenter(mark);
    await _advance(tester, 430);
    expect(tester.getCenter(mark).dy, lessThan(origin.dy));
    await tester.pumpWidget(_graph([_attempt(2, {})]));
    expect(tester.getCenter(mark), origin);
    expect(tester.binding.transientCallbackCount, 0);
  });

  testWidgets('Only the successful fallback returns, with its own usage', (
    tester,
  ) async {
    final paths = [
      _attempt(4, {
        'request_id': 1,
        'provider': 'answer',
        'account': 'team',
        'tokens': {'input': 0, 'output': 84},
        'first_token_ms': 0,
        'tokens_per_second': 42.6,
        'elapsed_ms': 2094,
      }),
      _attempt(3, {'request_id': 1, 'body_error': 'incomplete'}),
      _attempt(2, {'request_id': 1, 'body_error': 'cancelled'}),
      _attempt(1, {'status': 503, 'reason': 'Unavailable'}),
    ];
    await tester.pumpWidget(_graph(paths, arrivals: {1, 2, 3, 4}));
    await tester.pump();
    expect(find.text('Codex'), findsOneWidget);
    expect(find.byIcon(CrabforgeSymbols.checkCircle), findsOneWidget);
    expect(find.text('upstream · team'), findsOneWidget);
    expect(find.text('Input 0 tok'), findsOneWidget);
    expect(find.text('Output 84 tok'), findsOneWidget);
    expect(find.text('First token 0 ms'), findsOneWidget);
    expect(find.text('42.6 tok/s'), findsOneWidget);
    expect(find.text('2094 ms'), findsOneWidget);
    expect(find.text('0 ms'), findsNothing);
    await _advance(tester, 1550);
    final reply = _icons(tester).single;
    expect(reply.dx, isPositive);
    expect(reply.dy, isNegative);
    await tester.pumpAndSettle();
    expect(tester.binding.transientCallbackCount, 0);
  });

  testWidgets('History keeps each account selectable without replaying it', (
    tester,
  ) async {
    int? selected;
    await tester.pumpWidget(
      _graph([
        _attempt(1, {'account': 'office', 'elapsed_ms': 0}),
        _attempt(2, {
          'agent': 'editor',
          'account': 'personal',
          'tokens': {'output': 9},
        }),
      ], onSelected: (id) => selected = id),
    );
    await tester.pump();
    expect(_icons(tester), isEmpty);
    expect(tester.binding.transientCallbackCount, 0);
    expect(find.text('0 ms'), findsOneWidget);
    expect(find.textContaining('Input '), findsNothing);
    expect(find.text('Output 9 tok'), findsOneWidget);
    expect(find.textContaining('tok/s'), findsNothing);
    await tester.tap(find.text('upstream · personal'));
    expect(selected, 2);
    await tester.tap(find.text('upstream · office'));
    expect(selected, 1);
  });

  testWidgets('Narrow dark layouts retain measurements with motion disabled', (
    tester,
  ) async {
    addTearDown(() => tester.binding.setSurfaceSize(null));
    await tester.binding.setSurfaceSize(const Size(300, 580));
    final path = _attempt(1, {
      'account': 'long-account-name',
      'first_token_ms': 120,
      'tokens': {'input': 345, 'output': 23},
    });
    await tester.pumpWidget(
      _graph([path], arrivals: {1}, brightness: Brightness.dark),
    );
    await tester.pump();
    await _advance(tester, 200);
    expect(_icons(tester).single.dy, isNegative);
    await _advance(tester, 950);
    expect(_icons(tester).single.dy, isPositive);
    await _advance(tester, 190);
    final mark = find.byType(CrabforgeMark);
    expect(tester.getTopRight(mark).dy, lessThan(tester.getTopLeft(mark).dy));
    await tester.pumpWidget(
      _graph([path], reduced: true, scale: 2, brightness: Brightness.dark),
    );
    await tester.pumpAndSettle();
    expect(tester.getTopRight(mark).dy, tester.getTopLeft(mark).dy);
    expect(_layer, findsNothing);
    expect(find.text('Input 345 tok'), findsOneWidget);
    expect(find.text('Output 23 tok'), findsOneWidget);
    expect(find.text('First token 120 ms'), findsOneWidget);
    expect(find.byIcon(CrabforgeSymbols.checkCircle), findsOneWidget);
    expect(tester.takeException(), isNull);
    expect(tester.binding.transientCallbackCount, 0);
  });

  testWidgets('Clearing an empty search does not replay the last response', (
    tester,
  ) async {
    final paths = [_attempt(1, {})];
    await tester.pumpWidget(_graph(paths, arrivals: {1}));
    await tester.pumpAndSettle();
    await tester.pumpWidget(_graph([], arrivals: {1}));
    expect(find.byType(CrabforgeMark), findsNothing);
    await tester.pumpWidget(_graph(paths, arrivals: {1}));
    await _advance(tester, 220);
    expect(_icons(tester), isEmpty);
    expect(tester.binding.transientCallbackCount, 0);
  });

  testWidgets('A hidden completion stays idle while a new request departs', (
    tester,
  ) async {
    await tester.pumpWidget(
      _graph([
        _attempt(1, {'finished': false}),
      ]),
    );
    await tester.pump();
    await _advance(tester, 200);
    expect(_icons(tester).single.dx, isNegative);
    await tester.pumpWidget(_graph([]));
    expect(tester.binding.transientCallbackCount, 0);
    await tester.pumpWidget(_graph([], arrivals: {1}));
    expect(tester.binding.transientCallbackCount, 0);

    await tester.pumpWidget(
      _graph(
        [
          _attempt(1, {}),
          _attempt(2, {'status': 0, 'reason': '', 'provider': 'other'}),
        ],
        arrivals: {1},
      ),
    );
    await tester.pump();
    await _advance(tester, 220);
    final dispatch = _icons(tester).single;
    expect(dispatch.dx, isNegative);
    expect(dispatch.dy, isPositive);
    expect(find.byIcon(CrabforgeSymbols.checkCircle), findsOneWidget);
    await tester.pumpAndSettle();
    expect(tester.binding.transientCallbackCount, 0);
  });

  testWidgets('Restoring a waiting route shows only its eventual reply', (
    tester,
  ) async {
    addTearDown(() => tester.binding.setSurfaceSize(null));
    final history = _attempt(1, {});
    final waiting = _attempt(2, {'provider': 'other', 'finished': false});
    final paths = [history, waiting];
    await tester.pumpWidget(_graph(paths));
    await tester.pumpAndSettle();
    await tester.binding.setSurfaceSize(const Size(350, 600));
    await tester.pumpAndSettle();
    expect(find.text('other'), findsNothing);
    await tester.binding.setSurfaceSize(const Size(880, 600));
    await tester.pump();
    await _advance(tester, 220);
    expect(find.text('other'), findsOneWidget);
    expect(_icons(tester), isEmpty);
    expect(tester.binding.transientCallbackCount, 0);

    await tester.pumpWidget(
      _graph(
        [
          history,
          _attempt(2, {'provider': 'other'}),
        ],
        arrivals: {2},
      ),
    );
    await tester.pump();
    await _advance(tester, 300);
    expect(_icons(tester).single.dx, isPositive);
    await _advance(tester, 360);
    expect(_icons(tester).single.dx, isNegative);
    await tester.pumpAndSettle();
    expect(tester.binding.transientCallbackCount, 0);
  });

  testWidgets('Resizing does not replay an old completion snapshot', (
    tester,
  ) async {
    addTearDown(() => tester.binding.setSurfaceSize(null));
    final paths = [
      _attempt(1, {}),
      _attempt(2, {'provider': 'other'}),
    ];
    await tester.pumpWidget(_graph(paths, arrivals: {1, 2}));
    await tester.pumpAndSettle();
    await tester.binding.setSurfaceSize(const Size(350, 600));
    await tester.pumpAndSettle();
    expect(find.text('other'), findsNothing);
    await tester.binding.setSurfaceSize(const Size(880, 600));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 200));
    expect(find.text('other'), findsOneWidget);
    expect(_icons(tester), isEmpty);
    expect(tester.binding.transientCallbackCount, 0);
  });
}
