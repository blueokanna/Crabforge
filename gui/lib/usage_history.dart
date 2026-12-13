import 'dart:convert';

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';

import 'backend_error.dart';
import 'language.dart';
import 'material_symbols.dart';
import 'route_activity.dart';
import 'src/rust/api.dart' as api;

typedef _Row = Map<String, dynamic>;

class UsageHistory extends StatefulWidget {
  const UsageHistory({super.key, required this.failedWrites});
  final int failedWrites;

  @override
  State<UsageHistory> createState() => _UsageHistoryState();
}

_Row _decode(String json) => jsonDecode(json) as _Row;

class _UsageHistoryState extends State<UsageHistory> {
  int days = 7;
  String dimension = 'model';
  bool busy = true;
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
      final raw = await api.usageHistory(days: days, by: dimension);
      final data = raw.length > 65536
          ? await compute(_decode, raw)
          : _decode(raw);
      if (!mounted) return;
      final rows = (data['groups'] as _Row).entries.toList(growable: false);
      if (dimension == 'day') {
        rows.sort((a, b) => b.key.compareTo(a.key));
      } else {
        rows.sort(
          (a, b) => (b.value['attempts'] as int).compareTo(
            a.value['attempts'] as int,
          ),
        );
      }
      total = data['total'] as _Row;
      skipped = data['invalid_rows'] as int;
      groups = rows;
      other = data['other']['attempts'] == 0 ? null : data['other'] as _Row;
    } catch (e) {
      error = backendError(e);
    } finally {
      if (mounted) setState(() => busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final s = context.strings;
    final material = MaterialLocalizations.of(context);
    final missing = skipped + widget.failedWrites;
    final dimensions = {
      'model': s.byModel,
      'account': s.byAccount,
      'key': s.byProviderKey,
      'gateway-key': s.gatewayKeys,
      'session': s.bySession,
      'client': s.clients,
      'route': s.routes,
      'day': s.byDay,
    };
    return AlertDialog(
      title: Text(s.usageHistory),
      content: SizedBox(
        width: 670,
        height: 500,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Row(
              children: [
                Expanded(
                  child: DropdownButton<int>(
                    isExpanded: true,
                    value: days,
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
                  ),
                ),
                IconButton(
                  tooltip: s.reload,
                  onPressed: busy ? null : load,
                  icon: const Icon(CrabforgeSymbols.refresh),
                ),
              ],
            ),
            DropdownButton<String>(
              isExpanded: true,
              value: dimension,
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
            ),
            Expanded(
              child: busy
                  ? const Center(child: CircularProgressIndicator())
                  : error != null
                  ? SingleChildScrollView(child: SelectableText(error!))
                  : ListView.separated(
                      key: ValueKey((days, dimension)),
                      itemCount: 1 + groups.length + (other == null ? 0 : 1),
                      separatorBuilder: (_, _) => const Divider(height: 28),
                      itemBuilder: (context, index) {
                        if (index == 0) {
                          return Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              if (missing > 0)
                                Text(
                                  '${s.usageIncomplete} ($missing)',
                                  style: TextStyle(
                                    color: Theme.of(context).colorScheme.error,
                                  ),
                                ),
                              _Summary(label: s.usageBreakdown, totals: total!),
                            ],
                          );
                        }
                        if (index > groups.length) {
                          return _Summary(label: s.usageOther, totals: other!);
                        }
                        final entry = groups[index - 1];
                        return _Summary(
                          label: entry.key,
                          totals: entry.value as _Row,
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
          child: Text(material.closeButtonLabel),
        ),
      ],
    );
  }
}

class _Summary extends StatelessWidget {
  const _Summary({required this.label, required this.totals});
  final String label;
  final _Row totals;

  @override
  Widget build(BuildContext context) {
    final s = context.strings;
    final t = routeUsage(totals['tokens'])!;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        SelectableText(label, style: Theme.of(context).textTheme.titleMedium),
        const SizedBox(height: 4),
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
            spacing: 16,
            runSpacing: 4,
            children: [
              Text('${s.usageWebSearches} ${totals['web_searches'] ?? 0}'),
              Text('${s.usagePageReads} ${totals['page_reads'] ?? 0}'),
            ],
          ),
        if (totals['measured'] != 0)
          Wrap(
            spacing: 16,
            runSpacing: 4,
            children: [
              Text(
                '${s.reportedTokens} (${totals['measured']}/${totals['attempts']})',
              ),
              Text('${s.tokenInput} ${t.input ?? '—'}'),
              Text('${s.tokenOutput} ${t.output ?? '—'}'),
              Text('${s.tokenCache} ${t.read} / ${t.write}'),
              if (t.writeHour != 0) Text('${s.cacheWriteHour} ${t.writeHour}'),
              Text('${s.tokenReasoning} ${t.reasoning}'),
              if (t.usd case final cost?)
                Text(
                  '${s.estimatedCost} (${totals['priced']}/${totals['measured']}) USD ${cost.toStringAsFixed(6)}',
                ),
            ],
          ),
      ],
    );
  }
}
