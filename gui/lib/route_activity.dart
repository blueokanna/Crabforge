import 'dart:math' as math;

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';

import 'appearance.dart';
import 'integration_icon.dart';
import 'language.dart';
import 'material_symbols.dart';
import 'workspace.dart';
import 'workspace_motion.dart';

part 'route_motion.dart';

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
      elapsed = data['elapsed_ms'] ?? 0,
      usage = routeUsage(data['tokens']),
      time = DateTime.fromMillisecondsSinceEpoch(data['at'] * 1000);

  final int id, requestId, status, elapsed, queued;
  final bool finished;
  final int? firstToken;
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

  bool get pending =>
      (status == 0 && reason.isEmpty) ||
      (status >= 200 && status < 300 && !finished && bodyError == null);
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
    _ when bodyError != null => scheme.error,
    >= 400 => scheme.error,
    _ => scheme.tertiary,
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
                  request: attempt.requestId,
                  pending: attempt.pending,
                  color: attempt.color(colors),
                ),
            ];
            _playback.update(lanes, widget.arrivals);
            // Keep the animated layer within the rails plus room for the arrival rings.
            final inset = horizontal
                ? math.max(0.0, (size.width - hubWidth) / 2 - gap - 28)
                : math.max(0.0, size.width - 54);
            final nodeWidth = horizontal
                ? (size.width - hubWidth) / 2 - gap
                : size.width - 38;
            final showMetrics =
                nodeWidth >= textScaler.scale(300) && textScaler.scale(16) < 21;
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
                detail: caller
                    ? attempt.model
                    : [attempt.upstream, ?attempt.account].join(' · '),
                indicator: caller ? null : attempt.outcome(context),
                metrics: caller || attempt.pending || !showMetrics
                    ? const []
                    : [
                        context.strings.routeElapsed(attempt.elapsed),
                        ...attempt.performance(context),
                      ],
                pending: attempt.pending,
                trackSpace: horizontal || caller
                    ? EdgeInsets.zero
                    : const EdgeInsets.only(right: 38),
                onTap: () => widget.onSelected(attempt.id),
              );
            }

            final hub = _RouteNode(
              color: colors.primary,
              icon: const CrabforgeMark(size: 29),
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
                    child: CustomPaint(
                      painter: _RouteRail(geometry, lanes, colors),
                    ),
                  ),
                  if (_playback.enabled)
                    Positioned(
                      left: inset,
                      right: horizontal ? inset : 0,
                      top: 0,
                      bottom: 0,
                      child: IgnorePointer(
                        child: RepaintBoundary(
                          child: CustomPaint(
                            willChange: true,
                            painter: _RouteCrabs(
                              geometry,
                              lanes,
                              colors,
                              _playback,
                              inset,
                            ),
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
    this.metrics = const [],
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
  final List<String> metrics;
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
        child: InkWell(
          onTap: onTap,
          borderRadius: radius,
          child: Padding(
            padding:
                const EdgeInsets.symmetric(horizontal: 11, vertical: 8) +
                trackSpace,
            child: Row(
              children: [
                if (hub)
                  DecoratedBox(
                    decoration: BoxDecoration(
                      color: colors.onPrimaryContainer,
                      shape: BoxShape.circle,
                    ),
                    child: Padding(
                      padding: const EdgeInsets.all(2),
                      child: icon,
                    ),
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
                        Row(
                          children: [
                            DecoratedBox(
                              decoration: BoxDecoration(
                                color: color,
                                shape: BoxShape.circle,
                              ),
                              child: const SizedBox.square(dimension: 6),
                            ),
                            const SizedBox(width: 5),
                            Flexible(
                              child: Text(
                                value,
                                overflow: TextOverflow.ellipsis,
                                maxLines: 1,
                                style: theme.textTheme.labelSmall?.copyWith(
                                  color: color,
                                ),
                              ),
                            ),
                          ],
                        ),
                    ],
                  ),
                ),
                if (metrics.isNotEmpty)
                  ConstrainedBox(
                    constraints: const BoxConstraints(maxWidth: 150),
                    child: Padding(
                      padding: const EdgeInsets.only(left: 6),
                      child: Column(
                        mainAxisSize: MainAxisSize.min,
                        crossAxisAlignment: CrossAxisAlignment.end,
                        children: [
                          for (final line in metrics)
                            Text(
                              line,
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: theme.textTheme.labelSmall?.copyWith(
                                color: colors.onSurfaceVariant,
                                fontFeatures: const [
                                  FontFeature.tabularFigures(),
                                ],
                              ),
                            ),
                        ],
                      ),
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
