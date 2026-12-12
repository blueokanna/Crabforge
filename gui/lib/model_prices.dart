import 'package:flutter/material.dart';

import 'language.dart';
import 'material_symbols.dart';

typedef PriceEdit = ({
  Map<String, double> prices,
  List<Map<String, dynamic>> tiers,
});

class ModelPrices extends StatefulWidget {
  const ModelPrices({
    super.key,
    required this.model,
    required this.prices,
    this.catalog,
    this.inherited,
    this.tiers = const [],
    this.thresholds,
    this.above,
  });

  final String model;
  final Map<String, dynamic>? prices;
  final Map<String, dynamic>? catalog;
  final Map<String, dynamic>? inherited;
  final List<Map<String, dynamic>> tiers;
  final Set<int>? thresholds;
  final int? above;

  @override
  State<ModelPrices> createState() => _ModelPricesState();
}

class _ModelPricesState extends State<ModelPrices> {
  static const keys = [
    'input',
    'output',
    'cache_read',
    'cache_write',
    'cache_write_1h',
  ];
  late final tiers = [...widget.tiers];
  late final threshold = TextEditingController(text: widget.above?.toString());
  late final fields = {
    for (final key in keys)
      key: TextEditingController(
        text: (widget.prices ?? widget.inherited ?? widget.catalog)?[key]
            ?.toString(),
      ),
  };

  @override
  void dispose() {
    threshold.dispose();
    for (final field in fields.values) {
      field.dispose();
    }
    super.dispose();
  }

  Future<void> editTier([Map<String, dynamic>? current]) async {
    final result = await showDialog<Map<String, dynamic>>(
      context: context,
      builder: (_) => ModelPrices(
        model: widget.model,
        prices: current?['prices'],
        above: current?['above'],
        thresholds: {
          for (final t in tiers)
            if (t != current) t['above'] as int,
        },
      ),
    );
    if (!mounted || result == null) return;
    setState(() {
      if (current != null) tiers.remove(current);
      tiers.add(result);
      tiers.sort((a, b) => (a['above'] as int).compareTo(b['above']));
    });
  }

  @override
  Widget build(BuildContext context) {
    final strings = context.strings;
    final isTier = widget.thresholds != null;
    final above = int.tryParse(threshold.text.trim(), radix: 10);
    final thresholdValid =
        !isTier ||
        (above != null && above > 0 && !widget.thresholds!.contains(above));
    final labels = [
      strings.tokenInput,
      strings.tokenOutput,
      strings.cacheReadPrice,
      strings.cacheWritePrice,
      strings.cacheWriteHour,
    ];
    final values = <String, double>{};
    final invalid = <String>{};
    for (final entry in fields.entries) {
      final text = entry.value.text.trim().replaceAll(',', '.');
      if (text.isEmpty && entry.key.startsWith('cache_')) continue;
      final number = double.tryParse(text);
      if (number == null || !number.isFinite || number < 0 || number > 1e9) {
        invalid.add(entry.key);
      } else {
        values[entry.key] = number;
      }
    }
    return AlertDialog(
      scrollable: true,
      title: Text(isTier ? strings.contextRate : strings.tokenRates),
      content: SizedBox(
        width: 390,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text(widget.model),
            if (isTier) ...[
              Text(
                strings.tokenRates,
                style: Theme.of(context).textTheme.bodySmall,
              ),
              const SizedBox(height: 16),
              TextField(
                controller: threshold,
                keyboardType: TextInputType.number,
                decoration: InputDecoration(
                  labelText: strings.contextAbove,
                  hintText: '272000',
                  errorText: thresholdValid || threshold.text.isEmpty
                      ? null
                      : strings.invalidPriceThreshold,
                  errorMaxLines: 3,
                ),
                onChanged: (_) => setState(() {}),
              ),
            ],
            for (final (source, catalog) in [
              if (widget.inherited case final rates?)
                ('${widget.model.split('/').first}/*', rates),
              if (widget.catalog case final rates?)
                (strings.catalogRates, rates),
            ])
              Padding(
                padding: const EdgeInsets.only(top: 8),
                child: Text(
                  '$source · ${[for (final (i, key) in keys.indexed)
                    if (catalog[key] != null) '${labels[i]} ${catalog[key]}'].join(' · ')}',
                  style: Theme.of(context).textTheme.bodySmall,
                ),
              ),
            for (final (i, key) in keys.indexed)
              Padding(
                padding: const EdgeInsets.only(top: 16),
                child: TextField(
                  controller: fields[key],
                  keyboardType: const TextInputType.numberWithOptions(
                    decimal: true,
                  ),
                  decoration: InputDecoration(
                    labelText: labels[i],
                    hintText: i == 2 || i == 3 ? fields['input']!.text : null,
                    errorText:
                        invalid.contains(key) && fields[key]!.text.isNotEmpty
                        ? '0 – 1 000 000 000'
                        : null,
                  ),
                  onChanged: (_) => setState(() {}),
                ),
              ),
            if (!isTier) ...[
              const Divider(height: 28),
              for (final tier in tiers)
                ListTile(
                  contentPadding: EdgeInsets.zero,
                  title: Text('${strings.contextAbove} ${tier['above']}'),
                  subtitle: Text(
                    '${strings.tokenInput} ${tier['prices']['input']} · ${strings.tokenOutput} ${tier['prices']['output']}',
                  ),
                  onTap: () => editTier(tier),
                  trailing: IconButton(
                    tooltip: strings.remove,
                    icon: const Icon(CrabforgeSymbols.delete),
                    onPressed: () => setState(() => tiers.remove(tier)),
                  ),
                ),
              if (tiers.length < 32)
                TextButton.icon(
                  onPressed: editTier,
                  icon: const Icon(CrabforgeSymbols.add),
                  label: Text(strings.contextRate),
                ),
            ],
          ],
        ),
      ),
      actions: [
        if (!isTier && widget.prices != null)
          TextButton(
            onPressed: () =>
                Navigator.pop<PriceEdit>(context, (prices: {}, tiers: [])),
            child: Text(strings.remove),
          ),
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: Text(strings.cancel),
        ),
        FilledButton(
          onPressed: invalid.isEmpty && thresholdValid
              ? () {
                  if (isTier) {
                    Navigator.pop(context, <String, dynamic>{
                      'above': above,
                      'prices': values,
                    });
                  } else {
                    Navigator.pop<PriceEdit>(context, (
                      prices: values,
                      tiers: tiers,
                    ));
                  }
                }
              : null,
          child: Text(strings.save),
        ),
      ],
    );
  }
}
