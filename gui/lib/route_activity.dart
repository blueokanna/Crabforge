import 'dart:math' as math;

import 'package:flutter/material.dart';

import 'integration_icon.dart';
import 'language.dart';
import 'material_symbols.dart';

class RouteAttempt {
  RouteAttempt(Map<String, dynamic> data)
    : id = data['id'],
      agent = data['agent'],
      session = data['session'],
      model = data['model'],
      provider = data['provider'],
      upstream = data['upstream_model'] ?? data['model'],
      groups = List<String>.from(data['via'] ?? const []),
      status = data['status'],
      reason = data['reason'] ?? '',
      elapsed = data['elapsed_ms'] ?? 0,
      time = DateTime.fromMillisecondsSinceEpoch(data['at'] * 1000);

  final int id, status, elapsed;
  final String? agent, session;
  final String model, provider, upstream, reason;
  final List<String> groups;
  final DateTime time;

  bool get pending => status == 0 && reason.isEmpty;
  bool get cancelled => status == 0 && !pending;

  String clientId(Map<String, String> clients) =>
      clients.entries.where((entry) => entry.value == agent).firstOrNull?.key ??
      agent ??
      '';

  IntegrationIcon providerIcon(Map<String, Map<String, dynamic>> providers) {
    final configuration = providers[provider];
    return configuration == null
        ? IntegrationIcon.provider(provider)
        : IntegrationIcon.configuredProvider(configuration);
  }

  Color color(ColorScheme scheme) => switch (status) {
    0 when pending => scheme.primary,
    0 => scheme.onSurfaceVariant,
    >= 400 => scheme.error,
    _ => scheme.tertiary,
  };

  bool matches(String query) => [
    agent,
    session,
    model,
    provider,
    upstream,
    status.toString(),
    reason,
    ...groups,
  ].whereType<String>().any((value) => value.toLowerCase().contains(query));

  String outcome(BuildContext context) => switch (status) {
    0 when pending => context.strings.routeAwaiting,
    0 => context.strings.routeCancelled,
    _ => '$status $reason',
  };
}

class RouteActivity extends StatefulWidget {
  const RouteActivity({
    super.key,
    required this.attempts,
    required this.clients,
    this.providers = const {},
    required this.onSelected,
    required this.selected,
  });

  final List<RouteAttempt> attempts;
  final Map<String, String> clients;
  final Map<String, Map<String, dynamic>> providers;
  final ValueChanged<int> onSelected;
  final int? selected;

  @override
  State<RouteActivity> createState() => _RouteActivityState();
}

class _RouteActivityState extends State<RouteActivity>
    with TickerProviderStateMixin {
  late final _traffic = AnimationController(
    vsync: this,
    duration: const Duration(milliseconds: 1450),
  );
  late final _arrival = AnimationController(
    vsync: this,
    duration: const Duration(milliseconds: 1150),
    value: 1,
  );
  int? _arrived;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _updateMotion();
  }

  @override
  void didUpdateWidget(RouteActivity oldWidget) {
    super.didUpdateWidget(oldWidget);
    final newest = widget.attempts.where((a) => !a.pending).firstOrNull?.id;
    final previous = oldWidget.attempts
        .where((a) => !a.pending)
        .firstOrNull
        ?.id;
    if (newest != null &&
        newest != previous &&
        !oldWidget.attempts.any((a) => a.id == newest && !a.pending)) {
      _arrived = newest;
      if (!MediaQuery.disableAnimationsOf(context)) _arrival.forward(from: 0);
    }
    _updateMotion();
  }

  void _updateMotion() {
    final reduced = MediaQuery.disableAnimationsOf(context);
    if (!reduced && widget.attempts.any((attempt) => attempt.pending)) {
      if (!_traffic.isAnimating) _traffic.repeat();
    } else {
      _traffic.stop();
    }
    if (reduced) _arrival.value = 1;
  }

  @override
  void dispose() {
    _traffic.dispose();
    _arrival.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    if (widget.attempts.isEmpty) return const SizedBox.shrink();
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    final motion = !MediaQuery.disableAnimationsOf(context);
    return DecoratedBox(
      decoration: BoxDecoration(
        borderRadius: BorderRadius.circular(24),
        border: Border.all(color: colors.outlineVariant),
        gradient: LinearGradient(
          begin: Alignment.topLeft,
          end: Alignment.bottomRight,
          colors: [colors.surfaceContainerLow, colors.surfaceContainerHigh],
        ),
      ),
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: RepaintBoundary(
          child: LayoutBuilder(
            builder: (context, bounds) {
              final horizontal =
                  bounds.maxWidth >= 650 &&
                  MediaQuery.textScalerOf(context).scale(16) < 21;
              final gap = horizontal ? 46.0 : 22.0;
              final hubWidth = horizontal ? 126.0 : bounds.maxWidth;
              final attempts = widget.attempts.take(4).toList(growable: false);
              final rowHeight = math.max(
                84.0,
                MediaQuery.textScalerOf(context).scale(52) + 32,
              );
              Widget node(RouteAttempt attempt, {required bool caller}) {
                final client = attempt.agent;
                return _RouteNode(
                  selected: widget.selected == attempt.id,
                  color: attempt.color(colors),
                  icon: caller
                      ? IntegrationIcon.client(attempt.clientId(widget.clients))
                      : attempt.providerIcon(widget.providers),
                  title: caller
                      ? widget.clients[client] ??
                            client ??
                            context.strings.routeUnknownClient
                      : attempt.provider,
                  detail: caller ? attempt.model : attempt.upstream,
                  indicator: caller ? null : attempt.outcome(context),
                  pending: attempt.pending,
                  onTap: () => widget.onSelected(attempt.id),
                );
              }

              Widget hub() => _RouteNode(
                color: colors.primary,
                icon: const Icon(CrabforgeSymbols.dns, size: 22),
                title: 'Crabforge',
                detail: context.strings.gateway,
                hub: true,
              );

              if (!horizontal) {
                final attempt = attempts.first;
                return Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    node(attempt, caller: true),
                    SizedBox(
                      height: gap,
                      child: _lines(
                        colors,
                        [attempt],
                        gap,
                        0,
                        0,
                        motion,
                        vertical: true,
                      ),
                    ),
                    hub(),
                    SizedBox(
                      height: gap,
                      child: _lines(
                        colors,
                        [attempt],
                        gap,
                        0,
                        1,
                        motion,
                        vertical: true,
                      ),
                    ),
                    node(attempt, caller: false),
                  ],
                );
              }
              Widget column(bool caller) => Expanded(
                child: Column(
                  children: [
                    for (final attempt in attempts)
                      SizedBox(
                        height: rowHeight,
                        child: Padding(
                          padding: const EdgeInsets.symmetric(vertical: 4),
                          child: node(attempt, caller: caller),
                        ),
                      ),
                  ],
                ),
              );
              return Stack(
                children: [
                  Positioned.fill(
                    child: _lines(colors, attempts, gap, hubWidth, 0, motion),
                  ),
                  Row(
                    textDirection: TextDirection.ltr,
                    children: [
                      column(true),
                      SizedBox(width: gap),
                      SizedBox(width: hubWidth, child: hub()),
                      SizedBox(width: gap),
                      column(false),
                    ],
                  ),
                ],
              );
            },
          ),
        ),
      ),
    );
  }

  Widget _lines(
    ColorScheme colors,
    List<RouteAttempt> attempts,
    double gap,
    double hub,
    int segment,
    bool motion, {
    bool vertical = false,
  }) => CustomPaint(
    painter: _RouteLines(
      colors,
      attempts,
      gap,
      hub,
      segment,
      vertical,
      motion,
      _traffic,
      _arrival,
      _arrived,
    ),
  );
}

class _RouteNode extends StatelessWidget {
  const _RouteNode({
    required this.color,
    required this.icon,
    required this.title,
    required this.detail,
    this.indicator,
    this.selected = false,
    this.pending = false,
    this.hub = false,
    this.onTap,
  });

  final Color color;
  final Widget icon;
  final String title, detail;
  final String? indicator;
  final bool selected, pending, hub;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    final radius = BorderRadius.circular(16);
    return Semantics(
      selected: onTap == null ? null : selected,
      child: Material(
        color: hub ? colors.primaryContainer : colors.surfaceContainerLowest,
        shape: RoundedRectangleBorder(
          borderRadius: radius,
          side: BorderSide(
            color: selected || pending ? color : colors.outlineVariant,
          ),
        ),
        clipBehavior: Clip.antiAlias,
        child: InkWell(
          onTap: onTap,
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
            child: Row(
              children: [
                if (hub)
                  IconTheme.merge(
                    data: IconThemeData(color: colors.onPrimaryContainer),
                    child: icon,
                  )
                else
                  DecoratedBox(
                    decoration: BoxDecoration(
                      color: colors.surfaceContainerHigh,
                      borderRadius: BorderRadius.circular(10),
                    ),
                    child: SizedBox.square(
                      dimension: 36,
                      child: Center(child: icon),
                    ),
                  ),
                const SizedBox(width: 9),
                Expanded(
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        title,
                        overflow: TextOverflow.ellipsis,
                        maxLines: 1,
                        style: theme.textTheme.titleSmall?.copyWith(
                          color: hub ? colors.onPrimaryContainer : null,
                        ),
                      ),
                      Text(
                        detail,
                        overflow: TextOverflow.ellipsis,
                        maxLines: 1,
                        style: theme.textTheme.bodySmall?.copyWith(
                          color: hub
                              ? colors.onPrimaryContainer
                              : colors.onSurfaceVariant,
                        ),
                      ),
                      if (indicator case final value?)
                        Text(
                          value,
                          overflow: TextOverflow.ellipsis,
                          maxLines: 1,
                          style: theme.textTheme.labelSmall?.copyWith(
                            color: color,
                          ),
                        ),
                    ],
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class _RouteLines extends CustomPainter {
  _RouteLines(
    this.colors,
    this.attempts,
    this.gap,
    this.hub,
    this.segment,
    this.vertical,
    this.motion,
    this.traffic,
    this.arrival,
    this.arrived,
  ) : super(repaint: motion ? Listenable.merge([traffic, arrival]) : null);

  final ColorScheme colors;
  final List<RouteAttempt> attempts;
  final double gap, hub;
  final int segment;
  final bool vertical, motion;
  final Animation<double> traffic, arrival;
  final int? arrived;

  @override
  void paint(Canvas canvas, Size size) {
    final left = (size.width - hub) / 2;
    for (var index = attempts.length - 1; index >= 0; index--) {
      final attempt = attempts[index];
      final color = attempt.color(colors);
      final y = size.height * (index + 0.5) / attempts.length;
      final center = size.height / 2;
      final paths = vertical
          ? [
              Path()
                ..moveTo(size.width / 2, 0)
                ..lineTo(size.width / 2, size.height),
            ]
          : [
              Path()
                ..moveTo(left - gap, y)
                ..cubicTo(
                  left - gap / 2,
                  y,
                  left - gap / 2,
                  center,
                  left,
                  center,
                ),
              Path()
                ..moveTo(left + hub, center)
                ..cubicTo(
                  left + hub + gap / 2,
                  center,
                  left + hub + gap / 2,
                  y,
                  left + hub + gap,
                  y,
                ),
            ];
      for (final (leg, path) in paths.indexed) {
        canvas.drawPath(
          path,
          Paint()
            ..color = Color.alphaBlend(
              color.withValues(alpha: attempt.pending ? .72 : .34),
              colors.outlineVariant,
            )
            ..strokeWidth = attempt.pending ? 2.4 : 1.5
            ..style = PaintingStyle.stroke,
        );
        final animated =
            attempt.pending || (attempt.id == arrived && arrival.value < 1);
        if (!motion || !animated) continue;
        final position =
            (attempt.pending ? traffic.value : arrival.value) * 2 -
            (vertical ? segment : leg);
        if (position < 0 || position > 1) continue;
        final measure = path.computeMetrics().first;
        final point = measure
            .getTangentForOffset(position * measure.length)!
            .position;
        canvas.drawCircle(
          point,
          6,
          Paint()..color = color.withValues(alpha: .22),
        );
        canvas.drawCircle(point, 3, Paint()..color = color);
      }
    }
  }

  @override
  bool shouldRepaint(_RouteLines oldDelegate) =>
      oldDelegate.attempts != attempts ||
      oldDelegate.colors != colors ||
      oldDelegate.motion != motion ||
      oldDelegate.arrived != arrived ||
      oldDelegate.hub != hub ||
      oldDelegate.gap != gap ||
      oldDelegate.vertical != vertical ||
      oldDelegate.segment != segment;
}
