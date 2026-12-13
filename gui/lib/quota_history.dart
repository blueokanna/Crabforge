import 'package:flutter/material.dart';

import 'appearance.dart';
import 'backend_error.dart';
import 'language.dart';
import 'library_query.dart';
import 'material_symbols.dart';
import 'src/rust/api.dart' as api;

typedef _Series = ({String name, List<dynamic> points});
typedef _Point = ({DateTime at, double left, bool newCycle});

class QuotaHistory extends StatefulWidget {
  const QuotaHistory({super.key, required this.shared});
  final bool shared;
  @override
  State<QuotaHistory> createState() => _QuotaHistoryState();
}

class _QuotaHistoryState extends State<QuotaHistory> {
  late final Future<List<_Series>> series = load();

  Future<List<_Series>> load() async {
    final rows = await decodeLibraryResult(
      await api.quotaHistory(shared: widget.shared),
    );
    return [
      for (final account in rows.entries)
        for (final window in (account.value as Map).entries)
          if ((window.value as List).isNotEmpty)
            (
              name:
                  '${account.key.split('|').first} · ${window.key} · ${account.key.substring((account.key.length - 6).clamp(0, account.key.length))}',
              points: window.value as List<dynamic>,
            ),
    ];
  }

  @override
  Widget build(BuildContext context) {
    final strings = context.strings;
    return AlertDialog(
      title: Row(
        spacing: MaterialSpacing.medium,
        children: [
          Icon(
            CrabforgeSymbols.timeline,
            color: Theme.of(context).colorScheme.primary,
          ),
          Expanded(
            child: Text(
              strings.quotaHistory,
              style: Theme.of(context).textTheme.headlineSmall,
            ),
          ),
        ],
      ),
      content: Container(
        width: 640,
        constraints: const BoxConstraints(maxHeight: 500),
        child: FutureBuilder<List<_Series>>(
          future: series,
          builder: (context, snapshot) {
            if (snapshot.hasError) {
              return SingleChildScrollView(
                child: SelectableText(backendError(snapshot.error!)),
              );
            }
            final rows = snapshot.data;
            if (rows == null) {
              return const Center(
                heightFactor: 3,
                child: CircularProgressIndicator(),
              );
            }
            if (rows.isEmpty) {
              return Center(
                heightFactor: 3,
                child: Text(strings.noQuotaHistory),
              );
            }
            return ListView.separated(
              shrinkWrap: true,
              itemCount: rows.length,
              separatorBuilder: (_, _) =>
                  const SizedBox(height: MaterialSpacing.medium),
              itemBuilder: (_, index) => _Window(series: rows[index]),
            );
          },
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: Text(MaterialLocalizations.of(context).closeButtonLabel),
        ),
      ],
    );
  }
}

class _Window extends StatefulWidget {
  const _Window({required this.series});
  final _Series series;
  @override
  State<_Window> createState() => _WindowState();
}

class _WindowState extends State<_Window> {
  late final points = widget.series.points
      .map(
        (p) => (
          at: DateTime.parse(p['at']).toLocal(),
          left: (p['left'] as num).toDouble(),
          newCycle: p['newCycle'] == true,
        ),
      )
      .toList(growable: false);
  late int selected = points.length - 1;

  void select(int index) {
    if (index != selected) setState(() => selected = index);
  }

  void inspect(double fraction) {
    final start = points.first.at.millisecondsSinceEpoch;
    final target =
        start + fraction * (points.last.at.millisecondsSinceEpoch - start);
    var low = 0;
    var high = points.length - 1;
    while (low < high) {
      final mid = (low + high) ~/ 2;
      if (points[mid].at.millisecondsSinceEpoch < target) {
        low = mid + 1;
      } else {
        high = mid;
      }
    }
    if (low > 0 &&
        target - points[low - 1].at.millisecondsSinceEpoch <
            points[low].at.millisecondsSinceEpoch - target) {
      low--;
    }
    select(low);
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final material = MaterialLocalizations.of(context);
    final point = points[selected];
    final sameDay = DateUtils.isSameDay(points.first.at, points.last.at);
    String tick(DateTime time) => sameDay
        ? material.formatTimeOfDay(TimeOfDay.fromDateTime(time))
        : material.formatShortDate(time);
    final colors = theme.colorScheme;
    final label =
        '${material.formatShortDate(point.at)} · ${material.formatTimeOfDay(TimeOfDay.fromDateTime(point.at))}';
    final balance = context.strings.quotaBalance(
      '${point.left.toStringAsFixed(2)}%',
    );
    return Card.filled(
      color: colors.surfaceContainerLowest,
      child: Padding(
        padding: const EdgeInsets.all(MaterialSpacing.large),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text(widget.series.name, style: theme.textTheme.titleMedium),
            const SizedBox(height: MaterialSpacing.small),
            Wrap(
              alignment: WrapAlignment.spaceBetween,
              spacing: MaterialSpacing.small,
              children: [
                Text(
                  balance,
                  style: theme.textTheme.titleMedium?.copyWith(
                    color: theme.colorScheme.primary,
                  ),
                ),
                Text(label, style: theme.textTheme.bodySmall),
              ],
            ),
            if (points.length > 1) ...[
              const SizedBox(height: MaterialSpacing.medium),
              Row(
                spacing: MaterialSpacing.small,
                children: [
                  SizedBox(
                    height: 136,
                    child: Column(
                      mainAxisAlignment: MainAxisAlignment.spaceBetween,
                      crossAxisAlignment: CrossAxisAlignment.end,
                      children: [
                        for (final n in [100, 50, 0])
                          Text(
                            '$n%',
                            style: theme.textTheme.labelSmall?.copyWith(
                              color: colors.onSurfaceVariant,
                            ),
                          ),
                      ],
                    ),
                  ),
                  Expanded(
                    child: LayoutBuilder(
                      builder: (context, box) {
                        void scrub(Offset offset) => inspect(
                          (offset.dx - 5) /
                              (box.maxWidth - 10).clamp(1, double.infinity),
                        );
                        return MouseRegion(
                          cursor: SystemMouseCursors.precise,
                          onHover: (e) => scrub(e.localPosition),
                          child: GestureDetector(
                            behavior: HitTestBehavior.opaque,
                            onTapDown: (e) => scrub(e.localPosition),
                            onHorizontalDragUpdate: (e) =>
                                scrub(e.localPosition),
                            child: CustomPaint(
                              painter: _Curve(points, selected, colors),
                              child: const SizedBox(
                                width: double.infinity,
                                height: 128,
                              ),
                            ),
                          ),
                        );
                      },
                    ),
                  ),
                ],
              ),
              Wrap(
                alignment: WrapAlignment.spaceBetween,
                spacing: MaterialSpacing.small,
                children: [
                  for (final p in [points.first, points.last])
                    Text(tick(p.at), style: theme.textTheme.labelSmall),
                ],
              ),
              Slider(
                // Opt in to Flutter's Material 3 slider while the legacy style is default.
                // ignore: deprecated_member_use
                year2023: false,
                value: selected.toDouble(),
                max: (points.length - 1).toDouble(),
                divisions: points.length - 1,
                semanticFormatterCallback: (_) => '$label · $balance',
                onChanged: (value) => select(value.round()),
              ),
            ],
          ],
        ),
      ),
    );
  }
}

class _Curve extends CustomPainter {
  _Curve(this.points, this.selected, this.colors);
  final List<_Point> points;
  final int selected;
  final ColorScheme colors;

  @override
  void paint(Canvas canvas, Size size) {
    final origin = points.first.at;
    final duration = points.last.at.difference(origin).inMilliseconds;
    if (duration <= 0) return;
    Offset position(int i) => Offset(
      5 +
          (size.width - 10) *
              points[i].at.difference(origin).inMilliseconds /
              duration,
      5 + (size.height - 10) * (1 - points[i].left / 100),
    );
    final guide = Paint()
      ..color = colors.outlineVariant
      ..strokeWidth = 1;
    for (final y in [5.0, size.height / 2, size.height - 5]) {
      canvas.drawLine(Offset(5, y), Offset(size.width - 5, y), guide);
    }
    final line = Path();
    final fill = Path();
    final dot = Paint()..color = colors.primary;
    for (var i = 0; i < points.length; i++) {
      final p = position(i);
      final start = i == 0 || points[i].newCycle;
      final end = i == points.length - 1 || points[i + 1].newCycle;
      if (start) {
        line.moveTo(p.dx, p.dy);
        fill.moveTo(p.dx, size.height - 5);
      } else {
        line.lineTo(p.dx, p.dy);
      }
      fill.lineTo(p.dx, p.dy);
      if (end) {
        fill.lineTo(p.dx, size.height - 5);
        fill.close();
      }
      if (start || end || points.length <= 20) canvas.drawCircle(p, 3, dot);
    }
    canvas.drawPath(
      fill,
      Paint()..color = colors.primary.withValues(alpha: 0.1),
    );
    final mark = position(selected);
    canvas.drawLine(
      Offset(mark.dx, 5),
      Offset(mark.dx, size.height - 5),
      guide..color = colors.secondary,
    );
    canvas.drawPath(
      line,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 2.5
        ..strokeJoin = StrokeJoin.round
        ..color = colors.primary,
    );
    canvas.drawCircle(mark, 5, Paint()..color = colors.primary);
    canvas.drawCircle(mark, 2, Paint()..color = colors.onPrimary);
  }

  @override
  bool shouldRepaint(_Curve old) =>
      old.selected != selected || old.points != points || old.colors != colors;
}
