import 'package:flutter/material.dart';

import 'language.dart';
import 'material_symbols.dart';
import 'model_limits.dart';

class _Policy {
  _Policy(Object? initial, Object? percentage)
    : mode = initial == null
          ? 'inherit'
          : tokenLimit('$initial') == null
          ? '$initial'
          : 'fixed',
      tokens = tokenLimit('$initial') == null ? '' : '$initial',
      percent = percentage?.toString() ?? '';

  String mode, tokens, percent;

  bool get validSize => mode != 'fixed' || tokenLimit(tokens) != null;
  bool get validPercent =>
      percent.trim().isEmpty ||
      RegExp(r'^(?:[1-9][0-9]?|100)$').hasMatch(percent.trim());
  Object? get value => switch (mode) {
    'inherit' => null,
    'fixed' => tokenLimit(tokens),
    _ => mode,
  };
}

class ClientCompaction extends StatefulWidget {
  const ClientCompaction({
    super.key,
    required this.config,
    required this.agents,
  });
  final Map<String, dynamic> config;
  final List<(String, String)> agents;

  @override
  State<ClientCompaction> createState() => _ClientCompactionState();
}

class _ClientCompactionState extends State<ClientCompaction> {
  static const clients = {
    'codex': 'Codex',
    'claude': 'Claude Code',
    'grok': 'Grok Build',
    'qwen': 'Qwen Code 0.x',
  };
  late final windows = ClientLimitDraft(widget.config, '*');
  late final policies = {
    'shared': _Policy(widget.config['compact'] ?? 'on', null),
    for (final id in clients.keys)
      id: _Policy(
        widget.config['agent_compact']?[id],
        widget.config['agent_compact_pct']?[id],
      ),
  };

  void submit() {
    final perClient = Map<String, dynamic>.from(
      widget.config['agent_compact'] ?? {},
    );
    final percentages = Map<String, dynamic>.from(
      widget.config['agent_compact_pct'] ?? {},
    );
    for (final id in clients.keys) {
      final policy = policies[id]!;
      perClient.remove(id);
      percentages.remove(id);
      if (policy.value != null) perClient[id] = policy.value;
      if (policy.percent.trim().isNotEmpty) {
        percentages[id] = int.parse(policy.percent.trim());
      }
    }
    final result = <String, dynamic>{
      ...widget.config,
      'agent_windows': clientLimitSettings(
        widget.config,
        '*',
        windows.value,
      )['agent_windows'],
      'agent_compact': perClient,
      'agent_compact_pct': percentages,
      'compact': policies['shared']!.value,
    };
    if (result['compact'] == 'on') result.remove('compact');
    Navigator.pop(context, result);
  }

  Widget section(String id) {
    final s = context.strings;
    final policy = policies[id]!;
    final shared = id == 'shared';
    final choices = {
      if (!shared) 'inherit': s.sharedPolicy,
      'on': '${s.automaticAuthHeader} · 272k',
      'fixed': s.fixedWindow,
      'window': s.defaultWindow,
      'off': s.fullWindow,
    };
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const SizedBox(height: 16),
        Text(
          clients[id] ?? s.sharedPolicy,
          style: Theme.of(context).textTheme.titleMedium,
        ),
        const SizedBox(height: 12),
        if (id != 'qwen')
          DropdownButtonFormField<String>(
            icon: const Icon(CrabforgeSymbols.arrowDropDown),
            key: ValueKey('policy-$id'),
            initialValue: policy.mode,
            isExpanded: true,
            decoration: InputDecoration(labelText: s.compactPolicy),
            items: [
              for (final entry in choices.entries)
                DropdownMenuItem(
                  value: entry.key,
                  child: Text(entry.value, overflow: TextOverflow.ellipsis),
                ),
            ],
            onChanged: (value) {
              if (value != null) setState(() => policy.mode = value);
            },
          ),
        if (policy.mode == 'fixed') ...[
          const SizedBox(height: 16),
          TextFormField(
            key: ValueKey('compact-$id'),
            initialValue: policy.tokens,
            decoration: InputDecoration(
              labelText: s.compactAt,
              hintText: '272k',
              errorText: policy.validSize ? null : s.invalidLimit,
              errorMaxLines: 3,
            ),
            onChanged: (text) => setState(() => policy.tokens = text),
          ),
        ],
        if (!shared) ...[
          if (id != 'qwen') const SizedBox(height: 16),
          TextFormField(
            key: ValueKey('percent-$id'),
            initialValue: policy.percent,
            keyboardType: TextInputType.number,
            decoration: InputDecoration(
              labelText: s.compactPercent,
              hintText: '1–100',
              errorText: policy.validPercent ? null : s.percentRange,
              errorMaxLines: 3,
            ),
            onChanged: (text) => setState(() => policy.percent = text),
          ),
        ],
      ],
    );
  }

  @override
  Widget build(BuildContext context) {
    final s = context.strings;
    final valid =
        windows.valid &&
        policies.values.every((p) => p.validSize && p.validPercent);
    return AlertDialog(
      title: Text(s.longConversations),
      scrollable: true,
      content: SizedBox(
        width: 560,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text(s.compactHelp),
            section('shared'),
            for (final id in clients.keys) section(id),
            const SizedBox(height: 12),
            ClientLimitFields(
              draft: windows,
              agents: widget.agents,
              showThreshold: false,
              onChanged: () => setState(() {}),
            ),
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: Text(s.cancel),
        ),
        FilledButton(onPressed: valid ? submit : null, child: Text(s.save)),
      ],
    );
  }
}
