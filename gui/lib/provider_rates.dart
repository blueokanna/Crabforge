import 'package:flutter/material.dart';
import 'package:intl/intl.dart';

import 'language.dart';
import 'material_symbols.dart';

typedef _Window = Map<String, dynamic>;

double? _multiplier(String value) {
  final n = double.tryParse(value.trim().replaceAll(',', '.'));
  return n != null && n >= 0 && n <= 1000000 ? n : null;
}

class ProviderRates extends StatefulWidget {
  const ProviderRates({super.key, this.provider});
  final Map<String, dynamic>? provider;

  @override
  State<ProviderRates> createState() => ProviderRatesState();
}

class ProviderRatesState extends State<ProviderRates> {
  late String rate = widget.provider?['price_rate']?.toString() ?? '';
  late final windows = List<_Window>.from(
    widget.provider?['rate_windows'] ?? const [],
  );

  Map<String, dynamic> get settings => {
    if (rate.isNotEmpty) 'price_rate': _multiplier(rate),
    if (windows.isNotEmpty) 'rate_windows': windows,
  };

  Future<void> edit([int? index]) async {
    final updated = await showDialog<_Window>(
      context: context,
      builder: (_) =>
          _WindowDialog(window: index == null ? null : windows[index]),
    );
    if (mounted && updated != null) {
      setState(() {
        if (index == null) {
          windows.add(updated);
        } else {
          windows[index] = updated;
        }
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    final strings = context.strings;
    final weekdays = MaterialLocalizations.of(context).narrowWeekdays;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        TextFormField(
          initialValue: rate,
          decoration: InputDecoration(
            labelText: strings.priceMultiplier,
            hintText: '1.0',
            prefixText: '× ',
          ),
          keyboardType: const TextInputType.numberWithOptions(decimal: true),
          onChanged: (text) => rate = text.trim(),
          validator: (value) =>
              value == null ||
                  value.trim().isEmpty ||
                  _multiplier(value) != null
              ? null
              : '0 – 1 000 000',
          autovalidateMode: AutovalidateMode.onUserInteraction,
        ),
        for (final (i, window) in windows.indexed)
          ListTile(
            contentPadding: EdgeInsets.zero,
            title: Text(
              '${window['start']} – ${window['end']} UTC · × ${window['rate']}',
            ),
            subtitle: Text(
              [
                for (final day
                    in (window['days'] as List? ?? const []).cast<int>())
                  weekdays[day % 7],
                ...(window['models'] as List? ?? const []).cast<String>(),
              ].join(' · '),
              maxLines: 2,
              overflow: TextOverflow.ellipsis,
            ),
            trailing: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                if (i > 0)
                  IconButton(
                    icon: const Icon(CrabforgeSymbols.arrowUpward),
                    tooltip: WidgetsLocalizations.of(context).reorderItemUp,
                    onPressed: () => setState(
                      () => windows.insert(i - 1, windows.removeAt(i)),
                    ),
                  ),
                IconButton(
                  icon: const Icon(CrabforgeSymbols.delete),
                  tooltip: strings.remove,
                  onPressed: () => setState(() => windows.removeAt(i)),
                ),
              ],
            ),
            onTap: () => edit(i),
          ),
        if (windows.length < 64)
          Align(
            alignment: AlignmentDirectional.centerStart,
            child: TextButton.icon(
              icon: const Icon(CrabforgeSymbols.add),
              label: Text(strings.priceWindow),
              onPressed: edit,
            ),
          ),
      ],
    );
  }
}

class _WindowDialog extends StatefulWidget {
  const _WindowDialog({this.window});
  final _Window? window;

  @override
  State<_WindowDialog> createState() => _WindowDialogState();
}

class _WindowDialogState extends State<_WindowDialog> {
  static final clock = RegExp(r'^(?:[01]\d|2[0-3]):[0-5]\d$');
  late final times = <String>[
    widget.window?['start'] ?? '00:00',
    widget.window?['end'] ?? '06:00',
  ];
  late final days = Set<int>.from(widget.window?['days'] ?? const []);
  late String rate = widget.window?['rate']?.toString() ?? '1';
  late String models = (widget.window?['models'] as List?)?.join('\n') ?? '';

  @override
  Widget build(BuildContext context) {
    final strings = context.strings;
    final material = MaterialLocalizations.of(context);
    final locale = Localizations.localeOf(context).toString();
    final weekdays = DateFormat.EEEE(locale).dateSymbols.WEEKDAYS;
    final valid =
        times.every(clock.hasMatch) &&
        times.first != times.last &&
        _multiplier(rate) != null;
    return AlertDialog(
      scrollable: true,
      title: Text(strings.priceWindow),
      content: SizedBox(
        width: 450,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text(strings.priceWindowHelp),
            const SizedBox(height: 18),
            Row(
              children: [
                for (final i in [0, 1]) ...[
                  if (i == 1)
                    const Padding(
                      padding: EdgeInsets.symmetric(horizontal: 12),
                      child: Text('–'),
                    ),
                  Expanded(
                    child: TextFormField(
                      initialValue: times[i],
                      keyboardType: TextInputType.datetime,
                      decoration: InputDecoration(
                        labelText: i == 0
                            ? strings.priceStart
                            : strings.priceEnd,
                        hintText: 'HH:mm',
                      ),
                      onChanged: (s) => setState(() => times[i] = s.trim()),
                    ),
                  ),
                ],
              ],
            ),
            if (!times.every(clock.hasMatch) || times.first == times.last)
              Text(
                material.invalidTimeLabel,
                style: TextStyle(color: Theme.of(context).colorScheme.error),
              ),
            const SizedBox(height: 10),
            Wrap(
              spacing: 6,
              children: [
                for (var day = 1; day <= 7; day++)
                  FilterChip(
                    label: Text(material.narrowWeekdays[day % 7]),
                    tooltip: weekdays[day % 7],
                    showCheckmark: false,
                    selected: days.contains(day),
                    onSelected: (on) =>
                        setState(() => on ? days.add(day) : days.remove(day)),
                  ),
              ],
            ),
            const SizedBox(height: 16),
            TextFormField(
              initialValue: rate,
              keyboardType: const TextInputType.numberWithOptions(
                decimal: true,
              ),
              decoration: InputDecoration(
                labelText: strings.priceMultiplier,
                prefixText: '× ',
                errorText: _multiplier(rate) == null ? '0 – 1 000 000' : null,
              ),
              onChanged: (s) => setState(() => rate = s),
            ),
            const SizedBox(height: 16),
            TextFormField(
              initialValue: models,
              decoration: InputDecoration(labelText: strings.modelIds),
              minLines: 2,
              maxLines: 5,
              onChanged: (s) => models = s,
            ),
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: Text(strings.cancel),
        ),
        FilledButton(
          onPressed: !valid
              ? null
              : () {
                  final ids = models
                      .split('\n')
                      .map((s) => s.trim())
                      .where((s) => s.isNotEmpty)
                      .toSet();
                  Navigator.pop<_Window>(context, {
                    'start': times.first,
                    'end': times.last,
                    'rate': _multiplier(rate),
                    if (days.isNotEmpty) 'days': days.toList()..sort(),
                    if (ids.isNotEmpty) 'models': ids.toList(),
                  });
                },
          child: Text(strings.save),
        ),
      ],
    );
  }
}
