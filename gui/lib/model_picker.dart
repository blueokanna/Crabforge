import 'package:flutter/material.dart';

import 'appearance.dart';
import 'integration_icon.dart';
import 'language.dart';
import 'material_symbols.dart';

class ModelPickerField extends StatefulWidget {
  const ModelPickerField({
    super.key,
    required this.label,
    required this.models,
    required this.onSelected,
    this.value,
    this.noneLabel,
    this.automaticProviders = const [],
  });

  final String label;
  final Iterable<String> models;
  final List<String> automaticProviders;
  final String? value, noneLabel;
  final ValueChanged<String>? onSelected;

  String display(BuildContext context, String id) =>
      id.startsWith('provider:') && !id.contains('/')
      ? '${id.substring(9)} · ${context.strings.thinkingAuto}'
      : id;

  @override
  State<ModelPickerField> createState() => _ModelPickerFieldState();
}

class _ModelPickerFieldState extends State<ModelPickerField> {
  Future<void> _choose() async {
    final field = widget;
    final choice = await showDialog<String>(
      context: context,
      builder: (_) => _ModelPicker(
        title: field.label,
        models: field.models,
        automaticProviders: field.automaticProviders,
        selected: field.value,
        noneLabel: field.noneLabel,
      ),
    );
    if (!mounted || choice == null) return;
    if ((choice.isEmpty && widget.noneLabel != null) ||
        (choice.startsWith('provider:') &&
            widget.automaticProviders.contains(choice.substring(9))) ||
        widget.models.contains(choice)) {
      widget.onSelected?.call(choice);
    }
  }

  @override
  Widget build(BuildContext context) {
    final value = widget.value;
    final display = value == ''
        ? widget.noneLabel
        : value == null
        ? null
        : widget.display(context, value);
    return OutlinedButton(
      onPressed:
          widget.onSelected == null ||
              (widget.models.isEmpty &&
                  widget.automaticProviders.isEmpty &&
                  widget.noneLabel == null)
          ? null
          : _choose,
      style: OutlinedButton.styleFrom(
        shape: const RoundedRectangleBorder(borderRadius: MaterialShape.medium),
        padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
      ),
      child: Row(
        children: [
          Expanded(
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  widget.label,
                  style: display == null
                      ? null
                      : Theme.of(context).textTheme.labelMedium,
                ),
                if (display != null)
                  Text(display, maxLines: 1, overflow: TextOverflow.ellipsis),
              ],
            ),
          ),
          const SizedBox(width: 8),
          const Icon(CrabforgeSymbols.arrowDropDown),
        ],
      ),
    );
  }
}

class _ModelPicker extends StatefulWidget {
  const _ModelPicker({
    required this.title,
    required this.models,
    required this.automaticProviders,
    required this.selected,
    required this.noneLabel,
  });

  final String title;
  final Iterable<String> models;
  final List<String> automaticProviders;
  final String? selected, noneLabel;

  @override
  State<_ModelPicker> createState() => _ModelPickerState();
}

class _ModelPickerState extends State<_ModelPicker> {
  late final _index = [
    if (widget.noneLabel case final label?)
      (id: '', label: label, search: label.toLowerCase()),
    for (final provider in widget.automaticProviders)
      (
        id: 'provider:$provider',
        label: '$provider · ${context.strings.thinkingAuto}',
        search: provider.toLowerCase(),
      ),
    for (final id in widget.models.toSet())
      (id: id, label: id, search: id.toLowerCase()),
  ];
  late var _matches = _index;
  final _scroll = ScrollController();
  var _query = '';

  void _search(String text) {
    final query = text.trim().toLowerCase();
    if (query == _query) return;
    if (_scroll.hasClients) _scroll.jumpTo(0);
    setState(() {
      _query = query;
      _matches = query.isEmpty
          ? _index
          : _index
                .where((row) => row.search.contains(query))
                .toList(growable: false);
    });
  }

  @override
  void dispose() {
    _scroll.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final material = MaterialLocalizations.of(context);
    return Dialog(
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 520, maxHeight: 480),
        child: Column(
          children: [
            Padding(
              padding: const EdgeInsets.fromLTRB(20, 12, 8, 4),
              child: Row(
                children: [
                  Expanded(
                    child: Text(
                      widget.title,
                      style: theme.textTheme.titleLarge,
                    ),
                  ),
                  IconButton(
                    tooltip: material.closeButtonTooltip,
                    icon: const Icon(CrabforgeSymbols.close),
                    onPressed: () => Navigator.pop(context),
                  ),
                ],
              ),
            ),
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 8),
              child: TextField(
                autofocus: true,
                autocorrect: false,
                enableSuggestions: false,
                textInputAction: TextInputAction.search,
                decoration: InputDecoration(
                  labelText: material.searchFieldLabel,
                  prefixIcon: const Icon(CrabforgeSymbols.search),
                ),
                onChanged: _search,
                onSubmitted: (_) {
                  final choice =
                      _matches.where((m) => m.search == _query).firstOrNull ??
                      _matches.firstOrNull;
                  if (choice != null) Navigator.pop(context, choice.id);
                },
              ),
            ),
            Expanded(
              child: _matches.isEmpty
                  ? Center(child: Text(context.strings.noModelsFound))
                  : ListView.builder(
                      controller: _scroll,
                      padding: const EdgeInsets.fromLTRB(8, 0, 8, 12),
                      itemCount: _matches.length,
                      itemBuilder: (context, index) {
                        final row = _matches[index];
                        final selected = row.id == widget.selected;
                        final split = row.id.indexOf('/');
                        final provider = split < 0
                            ? row.id.startsWith('provider:')
                                  ? row.id.substring(9)
                                  : row.id
                            : row.id.substring(0, split);
                        return ListTile(
                          shape: const RoundedRectangleBorder(
                            borderRadius: MaterialShape.medium,
                          ),
                          selected: selected,
                          selectedTileColor:
                              theme.colorScheme.secondaryContainer,
                          leading: switch (provider) {
                            '' => const Icon(CrabforgeSymbols.close),
                            'group' ||
                            'auto' => const Icon(CrabforgeSymbols.accountTree),
                            _ => IntegrationIcon.provider(
                              provider,
                              model: split < 0
                                  ? null
                                  : row.id.substring(split + 1),
                            ),
                          },
                          title: Text(
                            row.label,
                            maxLines: 2,
                            overflow: TextOverflow.ellipsis,
                          ),
                          trailing: selected
                              ? const Icon(CrabforgeSymbols.check)
                              : null,
                          onTap: () => Navigator.pop(context, row.id),
                        );
                      },
                    ),
            ),
          ],
        ),
      ),
    );
  }
}
