import 'dart:math' as math;
import 'dart:ui' show PathMetric;

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';

import 'appearance.dart';
import 'integration_icon.dart';
import 'language.dart';
import 'workspace_motion.dart';

part 'route_motion.dart';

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
    this.arrivals = const {},
    required this.onSelected,
    required this.selected,
  });

  final List<RouteAttempt> attempts;
  final Map<String, String> clients;
  final Map<String, Map<String, dynamic>> providers;
  final Set<int> arrivals;
  final ValueChanged<int> onSelected;
  final int? selected;

  @override
  State<RouteActivity> createState() => _RouteActivityState();
}

class _RouteActivityState extends State<RouteActivity> {
  final _playback = _RoutePlayback();
  _RouteGeometry? _geometry;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _playback.bind(
      WorkspaceMotion.of(context),
      WorkspaceMotion.enabled(context),
    );
  }

  @override
  void dispose() {
    _playback.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    if (widget.attempts.isEmpty) {
      _playback.update(const [], const {});
      _geometry = null;
      return const SizedBox.shrink();
    }
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    final textScaler = MediaQuery.textScalerOf(context);
    return DecoratedBox(
      decoration: BoxDecoration(
        borderRadius: MaterialShape.extraLarge,
        border: Border.all(color: colors.outlineVariant),
        gradient: LinearGradient(
          begin: Alignment.topLeft,
          end: Alignment.bottomRight,
          colors: [colors.surfaceContainerLow, colors.surfaceContainerHigh],
        ),
      ),
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: LayoutBuilder(
          builder: (context, bounds) {
            final horizontal =
                bounds.maxWidth >= 650 && textScaler.scale(16) < 21;
            final attempts = widget.attempts
                .take(horizontal ? 4 : 1)
                .toList(growable: false);
            final callers = <String, RouteAttempt>{};
            final providers = <String, RouteAttempt>{};
            for (final attempt in attempts) {
              callers.putIfAbsent(
                attempt.clientId(widget.clients),
                () => attempt,
              );
              providers.putIfAbsent(attempt.provider, () => attempt);
            }
            final callerIds = callers.keys.toList(growable: false);
            final providerIds = providers.keys.toList(growable: false);
            final slots = [
              for (final attempt in attempts)
                (
                  callerIds.indexOf(attempt.clientId(widget.clients)),
                  providerIds.indexOf(attempt.provider),
                ),
            ];
            final counts = (callers.length, providers.length);
            final rowHeight = math.max(92.0, textScaler.scale(52) + 32);
            const gap = 54.0;
            const hubWidth = 150.0;
            const verticalGap = 30.0;
            final height = horizontal
                ? rowHeight * math.max(counts.$1, counts.$2)
                : rowHeight * 3 + verticalGap * 2;
            final size = Size(bounds.maxWidth, height);
            final geometry =
                _geometry?.matches(
                      size,
                      horizontal,
                      rowHeight,
                      counts,
                      slots,
                    ) ==
                    true
                ? _geometry!
                : _geometry = _RouteGeometry(
                    size,
                    horizontal,
                    rowHeight,
                    counts,
                    slots,
                    gap,
                    hubWidth,
                    verticalGap,
                  );
            final lanes = [
              for (final attempt in attempts)
                (
                  id: attempt.id,
                  pending: attempt.pending,
                  color: attempt.color(colors),
                ),
            ];
            _playback.update(lanes, widget.arrivals);
            Widget node(RouteAttempt attempt, {required bool caller}) {
              final client = attempt.agent;
              return _RouteNode(
                key: ValueKey(
                  caller ? attempt.clientId(widget.clients) : attempt.provider,
                ),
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
                trackSpace: horizontal || caller
                    ? EdgeInsets.zero
                    : const EdgeInsets.only(right: 38),
                onTap: () => widget.onSelected(attempt.id),
              );
            }

            final hub = _RouteNode(
              color: colors.primary,
              icon: Image.asset(
                'crabforge-mark.png',
                package: 'crabforge_assets',
                width: 29,
                height: 29,
                cacheWidth: (29 * MediaQuery.devicePixelRatioOf(context))
                    .ceil(),
                color: colors.onPrimaryContainer,
                excludeFromSemantics: true,
              ),
              title: 'Crabforge',
              detail: context.strings.gateway,
              hub: true,
              trackSpace: horizontal
                  ? const EdgeInsets.only(bottom: 25)
                  : const EdgeInsets.only(right: 50),
            );

            Widget column(
              Iterable<RouteAttempt> nodes, {
              required bool caller,
            }) => Expanded(
              child: Column(
                mainAxisAlignment: MainAxisAlignment.center,
                children: [
                  for (final attempt in nodes)
                    SizedBox(
                      key: ValueKey(
                        caller
                            ? attempt.clientId(widget.clients)
                            : attempt.provider,
                      ),
                      height: rowHeight,
                      child: Padding(
                        padding: const EdgeInsets.symmetric(vertical: 4),
                        child: node(attempt, caller: caller),
                      ),
                    ),
                ],
              ),
            );
            return SizedBox(
              height: height,
              child: Stack(
                fit: StackFit.expand,
                children: [
                  if (horizontal)
                    Row(
                      textDirection: TextDirection.ltr,
                      children: [
                        column(callers.values, caller: true),
                        const SizedBox(width: gap),
                        SizedBox(
                          width: hubWidth,
                          height: rowHeight,
                          child: hub,
                        ),
                        const SizedBox(width: gap),
                        column(providers.values, caller: false),
                      ],
                    )
                  else
                    Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        SizedBox(
                          height: rowHeight,
                          child: node(attempts.single, caller: true),
                        ),
                        const SizedBox(height: verticalGap),
                        SizedBox(height: rowHeight, child: hub),
                        const SizedBox(height: verticalGap),
                        SizedBox(
                          height: rowHeight,
                          child: node(attempts.single, caller: false),
                        ),
                      ],
                    ),
                  IgnorePointer(
                    child: RepaintBoundary(
                      child: CustomPaint(
                        painter: _RouteRail(geometry, lanes, colors),
                      ),
                    ),
                  ),
                  if (_playback.enabled)
                    IgnorePointer(
                      child: RepaintBoundary(
                        child: CustomPaint(
                          painter: _RouteCrabs(
                            geometry,
                            lanes,
                            colors,
                            _playback,
                          ),
                        ),
                      ),
                    ),
                ],
              ),
            );
          },
        ),
      ),
    );
  }
}

class _RouteNode extends StatelessWidget {
  const _RouteNode({
    super.key,
    required this.color,
    required this.icon,
    required this.title,
    required this.detail,
    this.indicator,
    this.selected = false,
    this.pending = false,
    this.hub = false,
    this.trackSpace = EdgeInsets.zero,
    this.onTap,
  });

  final Color color;
  final Widget icon;
  final String title, detail;
  final String? indicator;
  final bool selected, pending, hub;
  final EdgeInsets trackSpace;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    final radius = hub
        ? MaterialShape.extraLarge
        : selected
        ? MaterialShape.largeIncreased
        : MaterialShape.large;
    return Semantics(
      selected: onTap == null ? null : selected,
      child: Material(
        color: hub
            ? colors.primaryContainer
            : selected
            ? colors.secondaryContainer
            : colors.surfaceContainerLowest,
        animationDuration: WorkspaceMotion.enabled(context)
            ? WorkspaceMotion.pageDuration
            : Duration.zero,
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
            padding:
                const EdgeInsets.symmetric(horizontal: 11, vertical: 8) +
                trackSpace,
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
                      borderRadius: MaterialShape.medium,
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
