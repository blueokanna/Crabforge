import 'package:flutter/material.dart';

import 'appearance.dart';
import 'backend_error.dart';
import 'backup_dialog.dart';
import 'language.dart';
import 'library_query.dart';
import 'material_symbols.dart';
import 'quota_history.dart';
import 'route_activity.dart';
import 'src/rust/api.dart' as api;

typedef _Row = Map<String, dynamic>;

typedef _Report = ({
  _Row total,
  int skipped,
  List<MapEntry<String, dynamic>> groups,
  _Row? other,
});

_Report _report(_Row data) {
  final rows = (data['groups'] as _Row).entries.toList(growable: false);
  if (data['by'] == 'day') {
    rows.sort((a, b) => b.key.compareTo(a.key));
  } else {
    rows.sort((a, b) {
      final attempts = (b.value['attempts'] as int).compareTo(
        a.value['attempts'] as int,
      );
      return attempts == 0 ? a.key.compareTo(b.key) : attempts;
    });
  }
  return (
    total: data['total'] as _Row,
    skipped: data['invalid_rows'] as int,
    groups: rows,
    other: data['other']['attempts'] == 0 ? null : data['other'] as _Row,
  );
}

class UsageHistory extends StatefulWidget {
  const UsageHistory({super.key, required this.failedWrites});
  final int failedWrites;

  @override
  State<UsageHistory> createState() => _UsageHistoryState();
}

class _UsageHistoryState extends State<UsageHistory> {
  int days = 7;
  String dimension = 'model';
  bool busy = true;
  bool shared = false;
  String? error;
  _Row? total;
  int skipped = 0;
  List<MapEntry<String, dynamic>> groups = const [];
  _Row? other;

  @override
  void initState() {
    super.initState();
    load();
  }

  Future<void> load() async {
    setState(() {
      busy = true;
      error = null;
    });
    try {
      final raw = await api.usageHistory(
        days: days,
        by: dimension,
        shared: shared,
      );
      if (!mounted) return;
      final data = await decodeLibraryView(raw, _report);
      if (!mounted) return;
      total = data.total;
      skipped = data.skipped;
      groups = data.groups;
      other = data.other;
    } catch (e) {
      error = backendError(e);
    } finally {
      if (mounted) setState(() => busy = false);
    }
  }

  Future<void> syncUsage() async {
    final applied = await showDialog<bool>(
      context: context,
      builder: (_) => const BackupDialog(action: BackupAction.syncUsage),
    );
    if (!mounted) return;
    if (applied == true) {
      shared = true;
      dimension = 'device';
    }
    await load();
  }

  @override
  Widget build(BuildContext context) {
    final s = context.strings;
    final material = MaterialLocalizations.of(context);
    final missing = skipped + widget.failedWrites;
    final dimensions = {
      if (shared) 'device': s.byDevice,
      'model': s.byModel,
      if (!shared) ...{
        'account': s.byAccount,
        'key': s.byProviderKey,
        'gateway-key': s.gatewayKeys,
        'session': s.bySession,
        'route': s.routes,
      },
      'client': s.clients,
      'day': s.byDay,
    };
    final theme = Theme.of(context);
    final daysPicker = DropdownButtonFormField<int>(
      key: ValueKey(days),
      icon: const Icon(CrabforgeSymbols.arrowDropDown),
      decoration: const InputDecoration(
        prefixIcon: Icon(CrabforgeSymbols.history),
      ),
      isExpanded: true,
      initialValue: days,
      items: [
        for (final n in [1, 7, 30])
          DropdownMenuItem(
            value: n,
            child: Text(
              n == 1
                  ? material.formatShortDate(DateTime.now())
                  : s.usageDays(n),
              overflow: TextOverflow.ellipsis,
            ),
          ),
      ],
      onChanged: busy
          ? null
          : (value) {
              days = value!;
              load();
            },
    );
    final grouping = DropdownButtonFormField<String>(
      key: ValueKey((dimension, shared)),
      icon: const Icon(CrabforgeSymbols.arrowDropDown),
      decoration: const InputDecoration(
        prefixIcon: Icon(CrabforgeSymbols.tune),
      ),
      isExpanded: true,
      initialValue: dimension,
      items: [
        for (final entry in dimensions.entries)
          DropdownMenuItem(
            value: entry.key,
            child: Text(entry.value, overflow: TextOverflow.ellipsis),
          ),
      ],
      onChanged: busy
          ? null
          : (value) {
              dimension = value!;
              load();
            },
    );
    return AlertDialog(
      title: Row(
        children: [
          Expanded(
            child: Text(
              shared ? s.sharedUsage : s.usageHistory,
              style: theme.textTheme.headlineSmall,
            ),
          ),
          IconButton.filledTonal(
            isSelected: shared,
            tooltip: shared ? s.usageHistory : s.sharedUsage,
            onPressed: busy
                ? null
                : () {
                    shared = !shared;
                    dimension = shared ? 'device' : 'model';
                    load();
                  },
            icon: const Icon(CrabforgeSymbols.devices),
          ),
          IconButton(
            tooltip: s.reload,
            onPressed: busy ? null : load,
            icon: const Icon(CrabforgeSymbols.refresh),
          ),
        ],
      ),
      content: Container(
        width: 670,
        constraints: const BoxConstraints(maxHeight: 500),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            if (MediaQuery.sizeOf(context).width < 600 ||
                MediaQuery.textScalerOf(context).scale(16) > 20)
              Column(
                spacing: MaterialSpacing.small,
                children: [daysPicker, grouping],
              )
            else
              Row(
                spacing: MaterialSpacing.medium,
                children: [
                  Expanded(child: daysPicker),
                  Expanded(child: grouping),
                ],
              ),
            const SizedBox(height: MaterialSpacing.large),
            Flexible(
              child: busy
                  ? const SizedBox(
                      height: 144,
                      child: Center(child: CircularProgressIndicator()),
                    )
                  : error != null
                  ? SingleChildScrollView(child: SelectableText(error!))
                  : ListView.separated(
                      key: ValueKey((days, dimension, shared)),
                      shrinkWrap: true,
                      itemCount: 1 + groups.length + (other == null ? 0 : 1),
                      separatorBuilder: (_, _) =>
                          const SizedBox(height: MaterialSpacing.small),
                      itemBuilder: (context, index) {
                        if (index == 0) {
                          return Column(
                            crossAxisAlignment: CrossAxisAlignment.stretch,
                            children: [
                              if (missing > 0)
                                Text(
                                  '${s.usageIncomplete} ($missing)',
                                  style: TextStyle(
                                    color: Theme.of(context).colorScheme.error,
                                  ),
                                ),
                              _Summary(
                                label: s.usageBreakdown,
                                totals: total!,
                                overall: true,
                              ),
                            ],
                          );
                        }
                        if (index > groups.length) {
                          return _Summary(label: s.usageOther, totals: other!);
                        }
                        final entry = groups[index - 1];
                        return _Summary(
                          label: dimension == 'device' && entry.key == 'this'
                              ? s.thisDevice
                              : entry.key,
                          totals: entry.value as _Row,
                        );
                      },
                    ),
            ),
          ],
        ),
      ),
      actions: [
        TextButton.icon(
          icon: const Icon(CrabforgeSymbols.timeline),
          label: Text(s.quotaHistory),
          onPressed: busy
              ? null
              : () => showDialog<void>(
                  context: context,
                  builder: (_) => QuotaHistory(shared: shared),
                ),
        ),
        FilledButton.tonalIcon(
          icon: const Icon(CrabforgeSymbols.sync),
          label: Text(s.syncUsage),
          onPressed: busy ? null : syncUsage,
        ),
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: Text(material.closeButtonLabel),
        ),
      ],
    );
  }
}

class _Summary extends StatelessWidget {
  const _Summary({
    required this.label,
    required this.totals,
    this.overall = false,
  });
  final bool overall;
  final String label;
  final _Row totals;

  @override
  Widget build(BuildContext context) {
    final s = context.strings;
    final t = routeUsage(totals['tokens'])!;
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    final ink = overall ? colors.onSecondaryContainer : colors.onSurface;
    return Card.filled(
      color: overall
          ? colors.secondaryContainer
          : colors.surfaceContainerLowest,
      child: Padding(
        padding: const EdgeInsets.all(MaterialSpacing.large),
        child: DefaultTextStyle(
          style: theme.textTheme.bodyMedium!.copyWith(color: ink),
          child: Column(
            spacing: MaterialSpacing.compact,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              SelectableText(
                label,
                style:
                    (overall
                            ? theme.textTheme.titleLarge
                            : theme.textTheme.titleMedium)
                        ?.copyWith(color: ink),
              ),
              Text(
                s.usageCounts(
                  totals['requests'],
                  totals['retried'],
                  totals['failed'],
                  totals['cancelled'],
                ),
              ),
              if (totals['credits'] case final num credits)
                Text(
                  '${s.usageCredits} · ${totals['credit_provider']} ${formatCredits(credits)} (${totals['credited']}/${totals['attempts']})',
                )
              else if ((totals['credited'] as int? ?? 0) > 0)
                Text(
                  '${s.usageCredits} (${totals['credited']}/${totals['attempts']})',
                ),
              if ((totals['web_searches'] as int? ?? 0) > 0 ||
                  (totals['page_reads'] as int? ?? 0) > 0)
                Wrap(
                  spacing: MaterialSpacing.large,
                  runSpacing: MaterialSpacing.compact,
                  children: [
                    Text(
                      '${s.usageWebSearches} ${totals['web_searches'] ?? 0}',
                    ),
                    Text('${s.usagePageReads} ${totals['page_reads'] ?? 0}'),
                  ],
                ),
              if (totals['measured'] != 0)
                Wrap(
                  spacing: MaterialSpacing.large,
                  runSpacing: MaterialSpacing.compact,
                  children: [
                    Text(
                      '${s.reportedTokens} (${totals['measured']}/${totals['attempts']})',
                    ),
                    Text('${s.tokenInput} ${t.input ?? '—'}'),
                    Text('${s.tokenOutput} ${t.output ?? '—'}'),
                    Text('${s.tokenCache} ${t.read} / ${t.write}'),
                    if (t.writeHour != 0)
                      Text('${s.cacheWriteHour} ${t.writeHour}'),
                    Text('${s.tokenReasoning} ${t.reasoning}'),
                    if (t.usd case final cost?)
                      Text(
                        '${s.estimatedCost} (${totals['priced']}/${totals['measured']}) USD ${cost.toStringAsFixed(6)}',
                      ),
                  ],
                ),
            ],
          ),
        ),
      ),
    );
  }
}
