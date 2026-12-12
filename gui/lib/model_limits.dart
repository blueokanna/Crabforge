import 'package:flutter/material.dart';

import 'backend_error.dart';
import 'language.dart';
import 'material_symbols.dart';

int? tokenLimit(String raw) {
  final match = RegExp(r'^(\d+)([km]?)$').firstMatch(raw.trim().toLowerCase());
  if (match == null) return null;
  final scale = switch (match[2]) {
    'k' => 1000,
    'm' => 1000000,
    _ => 1,
  };
  final count = int.tryParse(match[1]!);
  if (count == null || count <= 0 || count > 0xffffffff ~/ scale) return null;
  return count * scale;
}

typedef ClientLimits = ({int? compact, Map<String, int> windows});
typedef LimitEdit = ({
  int? window,
  int? output,
  String? alias,
  ClientLimits clients,
});

Map<String, dynamic> clientLimitSettings(
  Map<String, dynamic> config,
  String id,
  ClientLimits values,
) {
  final clients = <String, dynamic>{};
  for (final entry in (config['agent_windows'] as Map? ?? {}).entries) {
    final windows = Map<String, dynamic>.from(entry.value)..remove(id);
    if (windows.isNotEmpty) clients[entry.key] = windows;
  }
  for (final entry in values.windows.entries) {
    (clients[entry.key] ??= <String, dynamic>{})[id] = entry.value;
  }
  final compact = Map<String, dynamic>.from(config['model_compact'] ?? {})
    ..remove(id);
  if (values.compact != null) compact[id] = values.compact;
  return {'model_compact': compact, 'agent_windows': clients};
}

class ClientLimitDraft {
  ClientLimitDraft(Map<String, dynamic> config, String id)
    : compact = config['model_compact']?[id]?.toString() ?? '',
      windows = {
        for (final entry in (config['agent_windows'] as Map? ?? {}).entries)
          if (entry.value[id] != null)
            entry.key as String: entry.value[id].toString(),
      };

  String compact;
  final Map<String, String> windows;
  bool get valid => [
    compact,
    ...windows.values,
  ].every((v) => v.trim().isEmpty || tokenLimit(v) != null);
  ClientLimits get value => (
    compact: tokenLimit(compact),
    windows: {for (final e in windows.entries) e.key: ?tokenLimit(e.value)},
  );
}

class ClientLimitFields extends StatelessWidget {
  const ClientLimitFields({
    super.key,
    required this.draft,
    required this.onChanged,
    this.agents = const [],
    this.showThreshold = true,
  });
  final ClientLimitDraft draft;
  final VoidCallback onChanged;
  final List<(String, String)> agents;
  final bool showThreshold;

  @override
  Widget build(BuildContext context) {
    final s = context.strings;
    final clients = {
      'codex': 'Codex',
      'claude': 'Claude Code',
      'grok': 'Grok Build',
      'qwen': 'Qwen Code',
      'opencode': 'OpenCode',
      'dsh': 'DeepSeek Harness',
      'pi': 'Pi',
      'omp': 'Oh My Pi',
      'crush': 'Crush',
    };
    for (final (id, name) in agents) {
      if (draft.windows.containsKey(id)) clients.putIfAbsent(id, () => name);
    }
    for (final id in draft.windows.keys) {
      clients.putIfAbsent(id, () => id);
    }
    Widget field(
      String key,
      String label,
      String value,
      ValueChanged<String> update,
    ) => Padding(
      padding: const EdgeInsets.only(top: 14),
      child: TextFormField(
        key: ValueKey('client-limit-$key'),
        initialValue: value,
        decoration: InputDecoration(
          labelText: label,
          errorMaxLines: 3,
          helperText: key == 'compact'
              ? 'Codex · Claude Code · Grok Build'
              : null,
          helperMaxLines: 2,
          errorText: value.trim().isNotEmpty && tokenLimit(value) == null
              ? s.invalidLimit
              : null,
        ),
        onChanged: (v) {
          update(v);
          onChanged();
        },
      ),
    );
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (showThreshold)
          field(
            'compact',
            s.compactAt,
            draft.compact,
            (v) => draft.compact = v,
          ),
        ExpansionTile(
          trailing: const ExpansionArrow(),
          tilePadding: EdgeInsets.zero,
          title: Text(s.clientWindows),
          subtitle:
              draft.windows.values.any(
                (v) => v.trim().isNotEmpty && tokenLimit(v) == null,
              )
              ? Text(
                  s.invalidLimit,
                  style: TextStyle(color: Theme.of(context).colorScheme.error),
                )
              : null,
          childrenPadding: const EdgeInsets.only(bottom: 16),
          children: [
            Text(s.clientWindowsHelp),
            for (final entry in clients.entries)
              field(
                entry.key,
                entry.value,
                draft.windows[entry.key] ?? '',
                (v) => draft.windows[entry.key] = v,
              ),
            if (agents.any((entry) => !clients.containsKey(entry.$1))) ...[
              const SizedBox(height: 16),
              DropdownMenu<String>(
                trailingIcon: const Icon(CrabforgeSymbols.arrowDropDown),
                selectedTrailingIcon: const Icon(CrabforgeSymbols.arrowDropUp),
                key: ValueKey(clients.length),
                label: Text(s.clientPicker),
                expandedInsets: EdgeInsets.zero,
                menuHeight: 280,
                enableFilter: true,
                requestFocusOnTap: true,
                dropdownMenuEntries: [
                  for (final (id, name) in agents)
                    if (!clients.containsKey(id))
                      DropdownMenuEntry(value: id, label: name),
                ],
                onSelected: (id) {
                  if (id == null) return;
                  draft.windows[id] = '';
                  onChanged();
                },
              ),
            ],
          ],
        ),
      ],
    );
  }
}

class ModelLimits extends StatefulWidget {
  const ModelLimits({
    super.key,
    required this.model,
    required this.settings,
    this.configuration = const {},
    this.agents = const [],
    required this.apply,
  });

  final String model;
  final Map<String, dynamic> settings;
  final Map<String, dynamic> configuration;
  final List<(String, String)> agents;
  final Future<String> Function(LimitEdit edit) apply;

  @override
  State<ModelLimits> createState() => _ModelLimitsState();
}

class _ModelLimitsState extends State<ModelLimits> {
  late final clients = ClientLimitDraft(widget.configuration, widget.model);
  late final window = TextEditingController(
    text: widget.settings['context']?.toString(),
  );
  late final output = TextEditingController(
    text: widget.settings['output']?.toString(),
  );
  late final alias = TextEditingController(text: widget.settings['alias']);
  String? error;
  bool saving = false;

  @override
  void dispose() {
    window.dispose();
    output.dispose();
    alias.dispose();
    super.dispose();
  }

  Future<void> submit() async {
    setState(() {
      saving = true;
      error = null;
    });
    try {
      final name = alias.text.trim();
      final result = await widget.apply((
        window: tokenLimit(window.text),
        output: tokenLimit(output.text),
        clients: clients.value,
        alias: name == (widget.settings['alias'] ?? '') ? null : name,
      ));
      if (mounted) Navigator.pop(context, result);
    } catch (e) {
      if (mounted) {
        setState(() {
          saving = false;
          error = backendError(e);
        });
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final s = context.strings;
    bool valid(TextEditingController field) =>
        field.text.trim().isEmpty || tokenLimit(field.text) != null;
    Widget limit(TextEditingController field, String label, String key) =>
        Padding(
          padding: const EdgeInsets.only(top: 16),
          child: TextField(
            controller: field,
            enabled: !saving,
            decoration: InputDecoration(
              labelText: label,
              floatingLabelBehavior: FloatingLabelBehavior.always,
              hintText: widget.settings['inherited_$key']?.toString() ?? '—',
              errorText: valid(field) ? null : s.invalidLimit,
              errorMaxLines: 3,
            ),
            onChanged: (_) => setState(() => error = null),
          ),
        );
    return AlertDialog(
      scrollable: true,
      title: Text(s.modelLimits),
      content: SizedBox(
        width: 410,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text(widget.model, style: Theme.of(context).textTheme.titleMedium),
            const SizedBox(height: 8),
            Text(s.limitHelp),
            limit(window, s.contextWindow, 'context'),
            limit(output, s.outputLimit, 'output'),
            ClientLimitFields(
              draft: clients,
              agents: widget.agents,
              onChanged: () => setState(() => error = null),
            ),
            if (widget.settings['source'] != '*') ...[
              const Divider(height: 32),
              TextField(
                controller: alias,
                enabled: !saving,
                onChanged: (_) => setState(() => error = null),
                decoration: InputDecoration(
                  labelText: s.usageAlias,
                  hintText: widget.settings['source'],
                  floatingLabelBehavior: FloatingLabelBehavior.always,
                  helperText: s.usageAliasHelp,
                  helperMaxLines: 8,
                ),
              ),
            ],
            if (error != null)
              Padding(
                padding: const EdgeInsets.only(top: 10),
                child: Text(
                  error!,
                  style: TextStyle(color: Theme.of(context).colorScheme.error),
                ),
              ),
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: saving ? null : () => Navigator.pop(context),
          child: Text(s.cancel),
        ),
        FilledButton(
          onPressed: !saving && valid(window) && valid(output) && clients.valid
              ? submit
              : null,
          child: Text(s.save),
        ),
      ],
    );
  }
}
