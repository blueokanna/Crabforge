import 'package:flutter/material.dart';
import 'package:intl/intl.dart';

import 'appearance.dart';
import 'backend_error.dart';
import 'language.dart';
import 'library_query.dart';
import 'material_symbols.dart';
import 'src/rust/api.dart' as api;
import 'subscription_usage.dart' show quotaWindowTitle;

typedef _Series = ({
  String provider,
  String window,
  String account,
  List<_Point> points,
});
typedef _Point = ({DateTime at, double left, bool newCycle});

List<_Series> _series(LibraryResult rows) => [
  for (final account in rows.entries)
    for (final window in (account.value as Map).entries)
      if ((window.value as List).isNotEmpty)
        (
          provider: account.key.split('|').first,
          window: window.key as String,
          account: account.key.substring(account.key.length - 6),
          points: [
            for (final point in window.value as List)
              (
                at: DateTime.parse(point['at']).toLocal(),
                left: (point['left'] as num).toDouble(),
                newCycle: point['newCycle'] == true,
              ),
          ],
        ),
];

class QuotaHistory extends StatefulWidget {
  const QuotaHistory({super.key, required this.shared});
  final bool shared;
  @override
  State<QuotaHistory> createState() => _QuotaHistoryState();
}

class _QuotaHistoryState extends State<QuotaHistory> {
  late final Future<List<_Series>> series = load();

  Future<List<_Series>> load() async {
    final raw = await api.quotaHistory(shared: widget.shared);
    if (!mounted) return const [];
    return decodeLibraryView(raw, _series);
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
  List<_Point> get points => widget.series.points;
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
    final locale = Localizations.localeOf(context).toLanguageTag();
    final window = quotaWindowTitle(
      context,
      widget.series.window,
      NumberFormat.decimalPattern(locale),
    );
    final percent = NumberFormat.percentPattern(locale)
      ..minimumFractionDigits = 2
      ..maximumFractionDigits = 2;
    final label =
        '${material.formatShortDate(point.at)} · ${material.formatTimeOfDay(TimeOfDay.fromDateTime(point.at))}';
    final balance = context.strings.quotaBalance(
      percent.format(point.left / 100),
    );
    return Card.filled(
      color: colors.surfaceContainerLowest,
      child: Padding(
        padding: const EdgeInsets.all(MaterialSpacing.large),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text(
              '${widget.series.provider} · $window · ${widget.series.account}',
              style: theme.textTheme.titleMedium,
            ),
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
                              foregroundPainter: _Selection(
                                points,
                                selected,
                                colors,
                              ),
                              child: RepaintBoundary(
                                child: CustomPaint(
                                  painter: _Curve(points, colors),
                                  child: const SizedBox(
                                    width: double.infinity,
                                    height: 128,
                                  ),
                                ),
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

Offset _position(List<_Point> points, Size size, int index) {
  final start = points.first.at.millisecondsSinceEpoch;
  final duration = points.last.at.millisecondsSinceEpoch - start;
  final elapsed = points[index].at.millisecondsSinceEpoch - start;
  return Offset(
    5 + (size.width - 10) * (duration > 0 ? elapsed / duration : 0),
    5 + (size.height - 10) * (1 - points[index].left / 100),
  );
}

class _Curve extends CustomPainter {
  _Curve(this.points, this.colors);
  final List<_Point> points;
  final ColorScheme colors;

  @override
  void paint(Canvas canvas, Size size) {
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
      final p = _position(points, size, i);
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
    canvas.drawPath(
      line,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 2.5
        ..strokeJoin = StrokeJoin.round
        ..color = colors.primary,
    );
  }

  @override
  bool shouldRepaint(_Curve old) =>
      old.points != points || old.colors != colors;
}

// Pointer movement only changes the marker, even on a 6,000-point window.
class _Selection extends CustomPainter {
  _Selection(this.points, this.selected, this.colors);
  final List<_Point> points;
  final int selected;
  final ColorScheme colors;

  @override
  void paint(Canvas canvas, Size size) {
    final mark = _position(points, size, selected);
    canvas.drawLine(
      Offset(mark.dx, 5),
      Offset(mark.dx, size.height - 5),
      Paint()
        ..color = colors.secondary
        ..strokeWidth = 1,
    );
    canvas.drawCircle(mark, 5, Paint()..color = colors.primary);
    canvas.drawCircle(mark, 2, Paint()..color = colors.onPrimary);
  }

  @override
  bool shouldRepaint(_Selection old) =>
      old.selected != selected || old.points != points || old.colors != colors;
}
