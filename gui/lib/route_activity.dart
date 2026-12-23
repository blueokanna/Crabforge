import 'dart:math' as math;
import 'dart:ui' show PathMetric;

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';

import 'appearance.dart';
import 'integration_icon.dart';
import 'language.dart';
import 'material_symbols.dart';
import 'workspace.dart';
import 'workspace_motion.dart';

part 'route_motion.dart';

class RouteOverview extends StatelessWidget {
  const RouteOverview({
    super.key,
    required this.attempts,
    required this.running,
  });

  final List<RouteAttempt> attempts;
  final bool running;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    final strings = context.strings;
    final latest = <int, RouteAttempt>{};
    for (final attempt in attempts) {
      final previous = latest[attempt.requestId];
      if (previous == null || attempt.id > previous.id) {
        latest[attempt.requestId] = attempt;
      }
    }
    final metrics = [
      (strings.routeRequests, latest.length),
      (
        strings.routeInProgress,
        latest.values.where((attempt) => attempt.pending).length,
      ),
      (strings.routeAdditionalAttempts, attempts.length - latest.length),
      (
        strings.routeFailedRequests,
        latest.values
            .where(
              (attempt) =>
                  !attempt.pending && !attempt.answered && !attempt.cancelled,
            )
            .length,
      ),
    ];
    return Card.filled(
      color: colors.primaryContainer,
      shape: const RoundedRectangleBorder(
        borderRadius: MaterialShape.extraLarge,
      ),
      child: Padding(
        padding: const EdgeInsets.all(MaterialSpacing.inset),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          spacing: MaterialSpacing.large,
          children: [
            Row(
              spacing: MaterialSpacing.medium,
              children: [
                Icon(
                  CrabforgeSymbols.altRoute,
                  color: colors.onPrimaryContainer,
                ),
                Expanded(
                  child: Text(
                    running ? strings.running : strings.stopped,
                    style: theme.textTheme.titleMedium?.copyWith(
                      color: colors.onPrimaryContainer,
                    ),
                  ),
                ),
              ],
            ),
            LayoutBuilder(
              builder: (context, bounds) {
                const gap = MaterialSpacing.small;
                final preferred = MediaQuery.textScalerOf(context).scale(140);
                final available = ((bounds.maxWidth + gap) / (preferred + gap))
                    .floor();
                final columns = available >= 4 ? 4 : (available >= 2 ? 2 : 1);
                final width = (bounds.maxWidth - gap * (columns - 1)) / columns;
                return Wrap(
                  spacing: gap,
                  runSpacing: gap,
                  children: [
                    for (final (label, value) in metrics)
                      SizedBox(
                        width: width,
                        child: Card.filled(
                          color: colors.surfaceContainerLowest,
                          child: Padding(
                            padding: const EdgeInsets.all(
                              MaterialSpacing.medium,
                            ),
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                Text(
                                  '$value',
                                  style: theme.textTheme.headlineSmall
                                      ?.copyWith(
                                        fontWeight: FontWeight.w700,
                                        fontFeatures: const [
                                          FontFeature.tabularFigures(),
                                        ],
                                      ),
                                ),
                                Text(label, style: theme.textTheme.labelMedium),
                              ],
                            ),
                          ),
                        ),
                      ),
                  ],
                );
              },
            ),
          ],
        ),
      ),
    );
  }
}

String formatCredits(num value) {
  if (value == 0) return '0';
  final text = value.toStringAsPrecision(9);
  return text.contains('e') || !text.contains('.')
      ? text
      : text.replaceFirst(RegExp(r'\.?0+$'), '');
}

typedef RouteUsage = ({
  int? input,
  int? output,
  int read,
  int write,
  int writeHour,
  int reasoning,
  double? usd,
});

RouteUsage? routeUsage(Map<String, dynamic>? data) => data == null
    ? null
    : (
        input: data['input'] as int?,
        output: data['output'] as int?,
        read: data['cache_read'] as int? ?? 0,
        write: data['cache_write'] as int? ?? 0,
        writeHour: data['cache_write_1h'] as int? ?? 0,
        reasoning: data['reasoning'] as int? ?? 0,
        usd: (data['estimated_usd'] as num?)?.toDouble(),
      );

class RouteUsageSummary extends StatelessWidget {
  const RouteUsageSummary({
    super.key,
    required this.attempts,
    this.breakdown = true,
    this.requireAllPrices = false,
  });
  final Iterable<RouteAttempt> attempts;
  final bool breakdown;
  final bool requireAllPrices;

  @override
  Widget build(BuildContext context) {
    final measured = <RouteAttempt>[];
    final rows = <RouteUsage>[];
    final credits = <String, num>{};
    var searches = 0;
    var reads = 0;
    for (final attempt in attempts) {
      if (attempt.usage == null &&
          attempt.credits == null &&
          attempt.webSearches == 0 &&
          attempt.pageReads == 0) {
        continue;
      }
      searches += attempt.webSearches;
      reads += attempt.pageReads;
      measured.add(attempt);
      if (attempt.usage case final usage?) rows.add(usage);
      if (attempt.credits case final value?) {
        credits[attempt.provider] = (credits[attempt.provider] ?? 0) + value;
      }
    }
    if (measured.isEmpty) return const SizedBox.shrink();
    final strings = context.strings;
    final costs = rows
        .map((row) => row.usd)
        .whereType<double>()
        .toList(growable: false);
    String total(int? Function(RouteUsage) read) {
      final values = rows.map(read).whereType<int>();
      return values.isEmpty ? '—' : values.reduce((a, b) => a + b).toString();
    }

    final input = rows.fold<int>(0, (sum, r) => sum + (r.input ?? 0));
    final cached = rows.fold<int>(
      0,
      (sum, r) => sum + (r.input == null ? 0 : r.read),
    );
    final capacity = measured.length == 1
        ? measured.single.contextTokens
        : null;
    return Padding(
      padding: const EdgeInsets.only(top: 14),
      child: Wrap(
        spacing: 18,
        runSpacing: 6,
        children: [
          if (breakdown)
            TextButton(
              onPressed: () => showDialog<void>(
                context: context,
                builder: (_) => _UsageBreakdown(attempts: measured),
              ),
              child: Text('${strings.usageBreakdown} (${measured.length})'),
            )
          else if (rows.isNotEmpty)
            Text(
              '${strings.reportedTokens} (${rows.length})',
              style: Theme.of(context).textTheme.labelLarge,
            ),
          for (final entry in credits.entries)
            if (entry.value.isFinite)
              Text(
                '${strings.usageCredits} · ${entry.key} ${formatCredits(entry.value)}',
              ),
          if (searches > 0) Text('${strings.usageWebSearches} $searches'),
          if (reads > 0) Text('${strings.usagePageReads} $reads'),
          if (rows.isNotEmpty) ...[
            Text('${strings.tokenInput} ${total((r) => r.input)}'),
            Text('${strings.tokenOutput} ${total((r) => r.output)}'),
            Text(
              '${strings.tokenCache} ${total((r) => r.read)} / ${total((r) => r.write)}${input > 0 && cached <= input ? ' (${(100 * cached / input).toStringAsFixed(1)}%)' : ''}',
            ),
            if (rows.any((r) => r.writeHour != 0))
              Text('${strings.cacheWriteHour} ${total((r) => r.writeHour)}'),
            if (capacity != null && capacity > 0 && rows.single.input != null)
              Text(
                '${strings.contextUsed} $input / $capacity (${(100 * input / capacity).toStringAsFixed(1)}%)',
              ),
            Text('${strings.tokenReasoning} ${total((r) => r.reasoning)}'),
          ],
          if (costs.isNotEmpty &&
              (!requireAllPrices || costs.length == rows.length))
            Text(
              '${strings.estimatedCost} (${costs.length}/${rows.length}) USD ${costs.reduce((a, b) => a + b).toStringAsFixed(6)}',
            ),
        ],
      ),
    );
  }
}

enum _UsageDimension { session, account, model, gatewayKey }

class _UsageBreakdown extends StatefulWidget {
  const _UsageBreakdown({required this.attempts});
  final List<RouteAttempt> attempts;

  @override
  State<_UsageBreakdown> createState() => _UsageBreakdownState();
}

class _UsageBreakdownState extends State<_UsageBreakdown> {
  _UsageDimension dimension = _UsageDimension.session;

  @override
  Widget build(BuildContext context) {
    final strings = context.strings;
    final groups = <(String?, String?, String?), List<RouteAttempt>>{};
    for (final attempt in widget.attempts) {
      final key = switch (dimension) {
        _UsageDimension.session => (
          attempt.agent,
          attempt.session,
          attempt.gatewayKeyId,
        ),
        _UsageDimension.account => (attempt.provider, attempt.account, null),
        _UsageDimension.model => (
          attempt.provider,
          attempt.usageModel ?? attempt.upstream,
          null,
        ),
        _UsageDimension.gatewayKey => (null, null, attempt.gatewayKeyId),
      };
      (groups[key] ??= []).add(attempt);
    }
    final rows = groups.entries.toList(growable: false);
    return AlertDialog(
      title: Text(strings.usageBreakdown),
      content: SizedBox(
        width: 620,
        height: 460,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            DropdownButton<_UsageDimension>(
              icon: const Icon(CrabforgeSymbols.arrowDropDown),
              value: dimension,
              isExpanded: true,
              items: [
                for (final entry in {
                  _UsageDimension.session: strings.bySession,
                  _UsageDimension.account: strings.byAccount,
                  _UsageDimension.model: strings.byModel,
                  _UsageDimension.gatewayKey: strings.gatewayKeys,
                }.entries)
                  DropdownMenuItem(
                    value: entry.key,
                    child: Text(entry.value, overflow: TextOverflow.ellipsis),
                  ),
              ],
              onChanged: (v) => setState(() => dimension = v!),
            ),
            Expanded(
              child: ListView.separated(
                key: ValueKey(dimension),
                itemCount: rows.length,
                separatorBuilder: (_, _) => const Divider(height: 32),
                itemBuilder: (context, index) {
                  final row = rows[index];
                  final (owner, id, keyId) = row.key;
                  final name = row.value.last.gatewayKey;
                  final label = switch (dimension) {
                    _UsageDimension.session => [
                      ?name,
                      owner ?? strings.routeUnknownClient,
                      strings.routeSession(id ?? '—'),
                    ].join(' · '),
                    _UsageDimension.account => [owner, ?id].join(' · '),
                    _UsageDimension.model => '$owner/$id',
                    _UsageDimension.gatewayKey => [
                      ?name,
                      keyId ?? 'owner',
                    ].join(' · '),
                  };
                  return Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      SelectableText(
                        label,
                        style: Theme.of(context).textTheme.titleSmall,
                      ),
                      RouteUsageSummary(
                        attempts: row.value,
                        breakdown: false,
                        requireAllPrices:
                            dimension == _UsageDimension.model &&
                            row.value.any((a) => a.usageModel != null),
                      ),
                    ],
                  );
                },
              ),
            ),
          ],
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

class RouteAttempt {
  RouteAttempt(Map<String, dynamic> data)
    : id = data['id'],
      requestId = data['request_id'] ?? data['id'],
      agent = data['agent'],
      session = data['session'],
      account = data['account'],
      gatewayKey = data['gateway_key'],
      gatewayKeyId = data['gateway_key_id'],
      contextTokens = data['context_tokens'],
      model = data['model'],
      provider = data['provider'],
      upstream = data['upstream_model'] ?? data['model'],
      usageModel = data['usage_model'],
      served = data['served_model'],
      sentModel = data['sent_model'],
      credits = data['credits'],
      webSearches = data['web_searches'] ?? 0,
      pageReads = data['page_reads'] ?? 0,
      tierAsked = data['tier_asked'],
      tierSent = data['tier_sent'],
      tierServed = data['tier_served'],
      upstreamStop = data['upstream_stop'],
      queued = data['queued_ms'] ?? 0,
      swapped = data['swapped'] == true,
      groups = List<String>.from(data['via'] ?? const []),
      status = data['status'],
      finished = data['finished'] ?? true,
      firstToken = data['first_token_ms'],
      tokensPerSecond = (data['tokens_per_second'] as num?)?.toDouble(),
      bodyError = data['body_error'],
      reason = data['reason'] ?? '',
      reportedElapsed = data['elapsed_ms'],
      usage = routeUsage(data['tokens']),
      time = DateTime.fromMillisecondsSinceEpoch(data['at'] * 1000);

  final int id, requestId, status, queued;
  final bool finished;
  final int? reportedElapsed, firstToken;
  int get elapsed => reportedElapsed ?? 0;
  final double? tokensPerSecond;
  final RouteUsage? usage;
  final String? agent, session, account, bodyError;
  final String? gatewayKey, gatewayKeyId;
  final int? contextTokens;
  final String model, provider, upstream, reason;
  final String? served, usageModel, sentModel;
  final num? credits;
  final int webSearches, pageReads;
  final String? tierAsked, tierSent, tierServed, upstreamStop;
  final bool swapped;
  final List<String> groups;
  final DateTime time;

  bool get _successfulStatus => status >= 200 && status < 300;
  bool get pending =>
      bodyError == null &&
      ((status == 0 && reason.isEmpty) || (_successfulStatus && !finished));
  bool get answered => _successfulStatus && finished && bodyError == null;
  bool get cancelled => (status == 0 && !pending) || bodyError == 'cancelled';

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
    _ when pending => scheme.primary,
    _ when cancelled => scheme.onSurfaceVariant,
    _ when answered => scheme.tertiary,
    _ => scheme.error,
  };

  bool matches(String query) => query.startsWith('#')
      ? query == '#$requestId'
      : [
          agent,
          session,
          account,
          gatewayKey,
          gatewayKeyId,
          model,
          provider,
          upstream,
          sentModel,
          served,
          tierAsked,
          tierSent,
          tierServed,
          upstreamStop,
          status.toString(),
          reason,
          bodyError,
          ...groups,
        ].whereType<String>().any(
          (value) => value.toLowerCase().contains(query),
        );

  List<String> performance(BuildContext context) => [
    if (firstToken case final ms?)
      '${context.strings.routeFirstToken} ${context.strings.routeElapsed(ms)}',
    if (tokensPerSecond case final rate?) '${rate.toStringAsFixed(1)} tok/s',
  ];

  List<String> details(BuildContext context) {
    final strings = context.strings;
    return [
      if (queued > 0) '${strings.routeQueued} ${strings.routeElapsed(queued)}',
      if (sentModel != null) '${strings.sentModel} $sentModel',
      if (credits case final value?)
        '${strings.usageCredits} ${formatCredits(value)}',
      if (webSearches > 0) '${strings.usageWebSearches} $webSearches',
      if (pageReads > 0) '${strings.usagePageReads} $pageReads',
      if (tierAsked != null) '${strings.routeTierAsked} $tierAsked',
      if (tierSent != null && tierSent != tierAsked)
        '${strings.routeTierSent} $tierSent',
      if (tierServed != null) '${strings.routeTierServed} $tierServed',
      if (upstreamStop != null) '${strings.routeUpstreamStop} $upstreamStop',
    ];
  }

  String outcome(BuildContext context) => switch (status) {
    0 when pending => context.strings.routeAwaiting,
    _ when pending => context.strings.routeReceiving,
    0 => context.strings.routeCancelled,
    _ when bodyError != null && status >= 200 && status < 300 =>
      '$status · ${context.strings.routeBodyError(bodyError!)}',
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
    this.pendingIds,
    required this.onSelected,
    required this.selected,
  });

  final List<RouteAttempt> attempts;
  final Map<String, String> clients;
  final Map<String, Map<String, dynamic>> providers;
  final Set<int> arrivals;

  /// Pending attempts before search, selection and layout limit the visible paths.
  final Set<int>? pendingIds;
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
    final pendingIds =
        widget.pendingIds ??
        {
          for (final a in widget.attempts)
            if (a.pending) a.id,
        };
    if (widget.attempts.isEmpty) {
      _playback.update(const [], widget.arrivals, pendingIds);
      _geometry = null;
      return const SizedBox.shrink();
    }
    final colors = Theme.of(context).colorScheme;
    final scale = math.max(
      1.0,
      MediaQuery.textScalerOf(context).scale(12) / 12,
    );
    return DecoratedBox(
      decoration: BoxDecoration(
        borderRadius: MaterialShape.extraLarge,
        border: Border.all(color: colors.outlineVariant),
        gradient: RadialGradient(
          radius: 1.05,
          colors: [
            Color.alphaBlend(
              colors.primary.withValues(alpha: .18),
              colors.surfaceContainerLow,
            ),
            colors.surfaceContainerLow,
          ],
        ),
      ),
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: LayoutBuilder(
          builder: (context, bounds) {
            final horizontal = bounds.maxWidth >= 650 && scale < 1.32;
            final attempts = widget.attempts
                .take(horizontal ? 4 : 1)
                .toList(growable: false);
            final callers = <int, RouteAttempt>{};
            for (final attempt in attempts) {
              callers.putIfAbsent(attempt.requestId, () => attempt);
            }
            final requests = callers.keys.toList(growable: false);
            final slots = [
              for (final attempt in attempts)
                requests.indexOf(attempt.requestId),
            ];
            final lanes = [
              for (final attempt in attempts)
                (
                  id: attempt.id,
                  request: attempt.requestId,
                  pending: attempt.pending,
                  answered: attempt.answered,
                  color: attempt.color(colors),
                ),
            ];
            _playback.update(lanes, widget.arrivals, pendingIds);
            const inset = _RouteGeometry.inset;
            const verticalGap = 156.0;
            final gap = ((bounds.maxWidth - 650) * .42 + 210).clamp(
              210.0,
              520.0,
            );
            final heights = [
              for (final attempt in attempts)
                (attempts.length == 1 ? 164.0 : _RouteNode.height(attempt)) *
                    scale,
            ];
            final height = heights.reduce((a, b) => a + b);
            final size = horizontal
                ? Size(gap + 2 * inset, height)
                : const Size(80, verticalGap + 2 * inset);
            if (_geometry?.matches(size, horizontal, heights, slots) != true) {
              _geometry = _RouteGeometry(size, horizontal, heights, slots);
            }
            final geometry = _geometry!;
            final links = IgnorePointer(
              child: CustomPaint(
                painter: _RouteRail(geometry, lanes, colors),
                child: _playback.enabled
                    ? RepaintBoundary(
                        child: CustomPaint(
                          key: const ValueKey('route-flights'),
                          willChange: true,
                          painter: _RouteFlights(
                            geometry,
                            lanes,
                            colors,
                            _playback,
                          ),
                        ),
                      )
                    : null,
              ),
            );
            Widget node(RouteAttempt attempt, {required bool caller}) {
              final client = attempt.agent;
              return _RouteNode(
                key: ValueKey((caller, attempt.id)),
                attempt: attempt,
                caller: caller,
                horizontal: horizontal,
                showRequest: caller || callers.length > 1,
                selected: widget.selected == attempt.id,
                icon: caller
                    ? IntegrationIcon.client(attempt.clientId(widget.clients))
                    : attempt.providerIcon(widget.providers),
                title: caller
                    ? widget.clients[client] ??
                          client ??
                          context.strings.routeUnknownClient
                    : attempt.provider,
                onTap: () => widget.onSelected(attempt.id),
              );
            }

            if (!horizontal) {
              return Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  node(attempts.single, caller: true),
                  SizedBox(
                    height: verticalGap,
                    child: Stack(
                      clipBehavior: Clip.none,
                      fit: StackFit.expand,
                      children: [
                        _RouteHub(horizontal: false, playback: _playback),
                        Positioned(
                          left: 0,
                          top: -inset,
                          width: size.width,
                          height: size.height,
                          child: links,
                        ),
                      ],
                    ),
                  ),
                  node(attempts.single, caller: false),
                ],
              );
            }
            Widget column(
              Iterable<RouteAttempt> nodes, {
              required bool caller,
            }) => Expanded(
              child: Column(
                mainAxisAlignment: MainAxisAlignment.center,
                children: [
                  for (final (i, attempt) in nodes.indexed)
                    SizedBox(
                      key: ValueKey(attempt.id),
                      height: caller ? height / callers.length : heights[i],
                      child: Center(child: node(attempt, caller: caller)),
                    ),
                ],
              ),
            );
            return SizedBox(
              height: height,
              child: Stack(
                fit: StackFit.expand,
                children: [
                  Row(
                    textDirection: TextDirection.ltr,
                    children: [
                      column(callers.values, caller: true),
                      SizedBox(
                        width: gap,
                        child: _RouteHub(horizontal: true, playback: _playback),
                      ),
                      column(attempts, caller: false),
                    ],
                  ),
                  Center(
                    child: SizedBox.fromSize(size: size, child: links),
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

class _RouteHub extends StatelessWidget {
  const _RouteHub({required this.horizontal, required this.playback});
  final bool horizontal;
  final _RoutePlayback playback;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    const icon = CrabforgeMark(size: 56);
    final mark = DecoratedBox(
      decoration: ShapeDecoration(
        color: theme.colorScheme.primaryContainer,
        shape: const RoundedRectangleBorder(
          borderRadius: MaterialShape.extraLarge,
        ),
      ),
      child: SizedBox.square(
        dimension: _RouteGeometry.radius * 2,
        child: Center(
          child: playback.enabled
              ? SizedBox.square(
                  dimension: icon.size,
                  child: Flow(
                    clipBehavior: Clip.none,
                    delegate: _RouteMarkMotion(playback),
                    children: const [icon],
                  ),
                )
              : icon,
        ),
      ),
    );
    final name = Text(
      'Crabforge',
      maxLines: 1,
      overflow: TextOverflow.ellipsis,
      style: theme.textTheme.titleMedium?.copyWith(fontWeight: FontWeight.w700),
    );
    if (horizontal) {
      return Tooltip(
        message: context.strings.gateway,
        child: Stack(
          alignment: Alignment.center,
          children: [
            mark,
            Transform.translate(offset: const Offset(0, 46), child: name),
          ],
        ),
      );
    }
    return Row(
      textDirection: TextDirection.ltr,
      children: [
        const SizedBox(width: 8),
        mark,
        const SizedBox(width: 16),
        Expanded(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              name,
              Text(
                context.strings.gateway,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: theme.textTheme.bodySmall,
              ),
            ],
          ),
        ),
      ],
    );
  }
}

class _RouteNode extends StatelessWidget {
  const _RouteNode({
    super.key,
    required this.attempt,
    required this.caller,
    required this.horizontal,
    required this.showRequest,
    required this.icon,
    required this.title,
    required this.selected,
    required this.onTap,
  });

  final RouteAttempt attempt;
  final Widget icon;
  final String title;
  final bool caller, horizontal, showRequest, selected;
  final VoidCallback onTap;

  static double height(RouteAttempt attempt) {
    final tokens =
        attempt.usage?.input != null || attempt.usage?.output != null;
    final timing =
        attempt.firstToken != null || attempt.tokensPerSecond != null;
    return 102 +
        (tokens ? 23.0 : 0) +
        (timing ? 23.0 : 0) +
        (attempt.account == null ? 0 : 16);
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    final strings = context.strings;
    final color = attempt.color(colors);
    final answered = !caller && attempt.answered;
    final radius = selected
        ? MaterialShape.largeIncreased
        : MaterialShape.large;
    final detail = caller
        ? attempt.model
        : [attempt.upstream, ?attempt.account].join(' · ');
    final metric = theme.textTheme.labelSmall?.copyWith(
      color: colors.onSurfaceVariant,
      fontFeatures: const [FontFeature.tabularFigures()],
    );
    final tokens = [
      if (attempt.usage?.input case final n?) '${strings.tokenInput} $n tok',
      if (attempt.usage?.output case final n?) '${strings.tokenOutput} $n tok',
    ];
    final timing = attempt.performance(context);
    Widget line(String value, TextStyle? style, {int lines = 1}) => Tooltip(
      message: value,
      excludeFromSemantics: true,
      child: Text(
        value,
        maxLines: lines,
        overflow: TextOverflow.ellipsis,
        style: style,
      ),
    );
    Widget pair(List<Widget> children, {bool split = false}) {
      if (children.length == 1) return children.single;
      if (!horizontal) {
        return Wrap(
          spacing: 16,
          runSpacing: 4,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: children,
        );
      }
      return LayoutBuilder(
        builder: (_, bounds) => Row(
          spacing: 8,
          children: [
            Expanded(child: children.first),
            ConstrainedBox(
              constraints: BoxConstraints(
                maxWidth: bounds.maxWidth * (split ? .50 : .40),
              ),
              child: children.last,
            ),
          ],
        ),
      );
    }

    return Semantics(
      selected: selected,
      button: true,
      child: Material(
        color: selected
            ? colors.secondaryContainer
            : answered
            ? Color.alphaBlend(
                color.withValues(alpha: .10),
                colors.surfaceContainerLowest,
              )
            : colors.surfaceContainerLowest,
        animationDuration: WorkspaceMotion.enabled(context)
            ? WorkspaceMotion.pageDuration
            : Duration.zero,
        shape: RoundedRectangleBorder(
          borderRadius: radius,
          side: BorderSide(
            width: selected
                ? 2.5
                : answered
                ? 1.5
                : 1,
            color: selected || answered || attempt.pending
                ? color
                : MediaQuery.highContrastOf(context)
                ? colors.outline
                : colors.outlineVariant,
          ),
        ),
        child: InkWell(
          onTap: onTap,
          borderRadius: radius,
          child: Padding(
            padding: const EdgeInsets.all(12),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Row(
                  spacing: 10,
                  children: [
                    DecoratedBox(
                      decoration: BoxDecoration(
                        color: answered
                            ? colors.tertiaryContainer
                            : colors.surfaceContainerHigh,
                        borderRadius: MaterialShape.medium,
                      ),
                      child: SizedBox.square(
                        dimension: 38,
                        child: Center(child: icon),
                      ),
                    ),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Row(
                            spacing: 6,
                            children: [
                              Expanded(
                                child: line(
                                  title,
                                  theme.textTheme.titleSmall?.copyWith(
                                    fontWeight: FontWeight.w700,
                                  ),
                                ),
                              ),
                              if (showRequest)
                                ConstrainedBox(
                                  constraints: const BoxConstraints(
                                    maxWidth: 56,
                                  ),
                                  child: line('#${attempt.requestId}', metric),
                                ),
                            ],
                          ),
                          line(
                            detail,
                            theme.textTheme.bodySmall?.copyWith(
                              color: colors.onSurfaceVariant,
                            ),
                            lines: caller || attempt.account != null ? 2 : 1,
                          ),
                        ],
                      ),
                    ),
                  ],
                ),
                if (!caller) ...[
                  const SizedBox(height: 8),
                  pair([
                    Row(
                      mainAxisSize: MainAxisSize.min,
                      spacing: 4,
                      children: [
                        Icon(
                          answered
                              ? CrabforgeSymbols.checkCircle
                              : attempt.pending
                              ? CrabforgeSymbols.sync
                              : attempt.cancelled
                              ? CrabforgeSymbols.stop
                              : CrabforgeSymbols.error,
                          color: color,
                          size: 15,
                        ),
                        Flexible(
                          child: line(
                            attempt.outcome(context),
                            metric?.copyWith(
                              color: color,
                              fontWeight: FontWeight.w700,
                            ),
                          ),
                        ),
                      ],
                    ),
                    if (attempt.reportedElapsed case final ms?)
                      line(strings.routeElapsed(ms), metric),
                  ]),
                  if (tokens.isNotEmpty || timing.isNotEmpty)
                    const Divider(height: 10),
                  for (final values in [tokens, timing])
                    if (values.isNotEmpty)
                      pair([
                        for (final value in values) line(value, metric),
                      ], split: values == tokens),
                ],
              ],
            ),
          ),
        ),
      ),
    );
  }
}
