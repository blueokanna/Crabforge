import 'package:flutter/material.dart';

import 'backend_error.dart';
import 'language.dart';
import 'material_symbols.dart';
import 'model_picker.dart';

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
  String? wire,
  String? listedId,
  String? api,
  String? tier,
  bool? fastOffered,
  Map<String, String> agentTiers,
  ClientLimits clients,
});

class TierField extends StatelessWidget {
  const TierField({
    super.key,
    required this.value,
    required this.onChanged,
    this.limit = 'ultrafast',
    this.inherit = false,
    this.follow = true,
    this.label,
  });

  final String value;
  final String? limit, label;
  final bool inherit, follow;
  final ValueChanged<String>? onChanged;

  @override
  Widget build(BuildContext context) {
    final s = context.strings;
    final choices = {
      if (inherit) 'inherit': s.inheritTier,
      if (follow) 'usual': s.keyTierFollow,
      if (limit == 'priority' || limit == 'ultrafast') 'priority': 'Fast',
      if (limit == 'ultrafast' || limit == 'ultrafast-only')
        'ultrafast': 'Ultrafast',
    };
    final unavailable = !choices.containsKey(value);
    if (unavailable) {
      choices[value] = value == 'priority' ? 'Fast' : 'Ultrafast';
    }
    return Padding(
      padding: const EdgeInsets.only(top: 14),
      child: DropdownButtonFormField<String>(
        key: ValueKey((label, value, limit)),
        icon: const Icon(CrabforgeSymbols.arrowDropDown),
        isExpanded: true,
        initialValue: value,
        decoration: InputDecoration(
          labelText: label ?? s.modelSpeed,
          helperText: unavailable ? s.tierUnavailable : null,
          helperMaxLines: 2,
        ),
        items: [
          for (final e in choices.entries)
            DropdownMenuItem(
              value: e.key,
              enabled: !unavailable || e.key != value,
              child: Text(e.value, overflow: TextOverflow.ellipsis),
            ),
        ],
        onChanged: onChanged == null
            ? null
            : (v) {
                if (v != null) onChanged!(v);
              },
      ),
    );
  }
}

/// Keep a single editor mounted even for groups with thousands of members.
class TierOverrides extends StatefulWidget {
  const TierOverrides({
    super.key,
    required this.values,
    required this.onChanged,
    this.agents = const [],
    this.members,
    this.memberLimit,
    this.limit = 'ultrafast',
  });
  final Map<String, String> values;
  final List<(String, String)> agents;
  final Iterable<String>? members;
  final Future<String?> Function(String)? memberLimit;
  final String? limit;
  final void Function(String, String)? onChanged;

  @override
  State<TierOverrides> createState() => _TierOverridesState();
}

class _TierOverridesState extends State<TierOverrides> {
  String? selected;
  @override
  Widget build(BuildContext context) {
    final s = context.strings;
    final group = widget.members != null;
    final names = {for (final (id, name) in widget.agents) id: name};
    final ids = widget.members ?? {...names.keys, ...widget.values.keys};
    if (ids.isEmpty) return const SizedBox.shrink();
    final id = selected != null && ids.contains(selected)
        ? selected
        : widget.values.isEmpty
        ? null
        : ids.where(widget.values.containsKey).firstOrNull;
    final title = group ? s.memberSpeeds : s.clientSpeeds;
    return ExpansionTile(
      tilePadding: EdgeInsets.zero,
      trailing: const ExpansionArrow(),
      title: Text(title),
      subtitle: widget.values.isEmpty
          ? null
          : Text(
              widget.values.keys.take(3).map((k) => names[k] ?? k).join(' · '),
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
            ),
      childrenPadding: const EdgeInsets.only(bottom: 12),
      children: [
        if (group)
          ModelPickerField(
            label: s.selectMember,
            models: ids,
            value: id,
            onSelected: widget.onChanged == null
                ? null
                : (key) => setState(() => selected = key),
          )
        else
          DropdownButtonFormField<String>(
            key: const ValueKey('tier-client'),
            initialValue: id,
            decoration: InputDecoration(labelText: s.clientPicker),
            icon: const Icon(CrabforgeSymbols.arrowDropDown),
            isExpanded: true,
            items: [
              for (final key in ids)
                DropdownMenuItem(
                  value: key,
                  child: Text(
                    names[key] ?? key,
                    overflow: TextOverflow.ellipsis,
                  ),
                ),
            ],
            onChanged: widget.onChanged == null
                ? null
                : (v) => setState(() => selected = v),
          ),
        if (id != null) _override(id, group),
      ],
    );
  }

  Widget _override(String id, bool group) {
    Widget field(String? limit) => TierField(
      key: ValueKey('tier-$id'),
      value: widget.values[id] ?? 'inherit',
      limit: limit,
      inherit: true,
      follow: group,
      onChanged: widget.onChanged == null
          ? null
          : (v) {
              selected = id;
              widget.onChanged!(id, v);
            },
    );
    final load = widget.memberLimit;
    if (load == null) return field(widget.limit);
    // ExpansionTile mounts the lookup only while the overrides are visible.
    return _MemberTier(key: ValueKey(id), load: () => load(id), field: field);
  }
}

class _MemberTier extends StatefulWidget {
  const _MemberTier({super.key, required this.load, required this.field});
  final Future<String?> Function() load;
  final Widget Function(String?) field;

  @override
  State<_MemberTier> createState() => _MemberTierState();
}

class _MemberTierState extends State<_MemberTier> {
  late final limit = widget.load();

  @override
  Widget build(BuildContext context) => FutureBuilder<String?>(
    future: limit,
    builder: (_, result) {
      if (result.connectionState != ConnectionState.done) {
        return const Padding(
          padding: EdgeInsets.symmetric(vertical: 18),
          child: LinearProgressIndicator(),
        );
      }
      if (result.error case final error?) return Text(backendError(error));
      return widget.field(result.data);
    },
  );
}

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
  late final wire = TextEditingController(text: widget.settings['wire']);
  late final local = widget.model.substring(widget.model.indexOf('/') + 1);
  late final initialId = widget.settings['original_id'] == local ? '' : local;
  late final listedId = TextEditingController(text: initialId);
  late String api = widget.settings['api'] ?? 'auto';
  late String tier = widget.settings['tier'] ?? 'usual';
  late bool offered = widget.settings['fast_offered'] == true;
  late final agentTiers = Map<String, String>.from(
    widget.settings['agent_tiers'] ?? {},
  );
  final changedTiers = <String, String>{};
  bool aliasEdited = false;
  String get usageSource {
    final id = listedId.text.trim();
    if (id == initialId) return widget.settings['source'];
    final String target = id.isEmpty ? widget.settings['original_id'] : id;
    return target.split('/').last;
  }

  String? error;
  bool saving = false;

  @override
  void dispose() {
    window.dispose();
    output.dispose();
    alias.dispose();
    wire.dispose();
    listedId.dispose();
    super.dispose();
  }

  Future<void> submit() async {
    setState(() {
      saving = true;
      error = null;
    });
    try {
      final name = alias.text.trim();
      final upstream = wire.text.trim();
      final id = listedId.text.trim();
      final result = await widget.apply((
        window: tokenLimit(window.text),
        output: tokenLimit(output.text),
        clients: clients.value,
        alias: aliasEdited ? name : null,
        wire: upstream == (widget.settings['wire'] ?? '') ? null : upstream,
        listedId: id == initialId ? null : id,
        api: api == (widget.settings['api'] ?? 'auto') ? null : api,
        tier: tier == (widget.settings['tier'] ?? 'usual') ? null : tier,
        fastOffered: offered == (widget.settings['fast_offered'] == true)
            ? null
            : offered,
        agentTiers: changedTiers,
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
    final canOffer =
        (widget.settings['offer_apis'] as List?)?.contains(api) ??
        (widget.settings['offerable'] == true &&
            const {'auto', 'responses', 'chat'}.contains(api));
    final String? detected = widget.settings['tier_limits']?[api];
    final tierLimit = canOffer && offered
        ? (detected == 'ultrafast-only' ? 'ultrafast' : detected ?? 'priority')
        : detected;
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
      title: Text(s.modelLimits),
      content: SingleChildScrollView(
        child: SizedBox(
          width: 410,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Text(
                widget.model,
                style: Theme.of(context).textTheme.titleMedium,
              ),
              if (widget.settings['credits'] case {
                'rate': final num rate,
                'rate_was': final num previous,
              })
                Text(
                  '${s.creditRate} ${previous > 0 && previous != rate ? '$previous → ' : ''}$rate',
                ),
              const SizedBox(height: 8),
              Text(s.limitHelp),
              limit(window, s.contextWindow, 'context'),
              limit(output, s.outputLimit, 'output'),
              ClientLimitFields(
                draft: clients,
                agents: widget.agents,
                onChanged: () => setState(() => error = null),
              ),
              if (widget.settings['api_choices'] case final List choices
                  when local != '*' && choices.isNotEmpty) ...[
                const Divider(height: 32),
                DropdownButtonFormField<String>(
                  key: const ValueKey('model-api'),
                  initialValue: api,
                  icon: const Icon(CrabforgeSymbols.arrowDropDown),
                  isExpanded: true,
                  decoration: InputDecoration(labelText: s.modelApi),
                  items: [
                    for (final value in ['auto', ...choices.cast<String>()])
                      DropdownMenuItem(
                        value: value,
                        child: Text(switch (value) {
                          'auto' => s.thinkingAuto,
                          'chat' => 'Chat Completions',
                          'responses' => 'Responses',
                          'anthropic' => 'Anthropic Messages',
                          'gemini' => 'Gemini generateContent',
                          'decide' => 'System One',
                          _ => value,
                        }, overflow: TextOverflow.ellipsis),
                      ),
                  ],
                  onChanged: saving
                      ? null
                      : (value) => setState(() {
                          api = value ?? api;
                          error = null;
                        }),
                ),
              ],
              if (canOffer || offered)
                SwitchListTile.adaptive(
                  key: const ValueKey('offer-fast'),
                  contentPadding: EdgeInsets.zero,
                  title: Text(s.offerFast),
                  subtitle: Text(s.offerFastHelp),
                  value: offered,
                  onChanged: saving
                      ? null
                      : (v) => setState(() {
                          offered = v;
                          error = null;
                        }),
                ),
              if (local != '*' &&
                  (tierLimit != null ||
                      tier != 'usual' ||
                      agentTiers.isNotEmpty)) ...[
                TierField(
                  key: const ValueKey('model-tier'),
                  value: tier,
                  limit: tierLimit,
                  onChanged: saving
                      ? null
                      : (value) => setState(() {
                          tier = value;
                          error = null;
                        }),
                ),
                TierOverrides(
                  agents: widget.agents,
                  values: agentTiers,
                  limit: tierLimit,
                  onChanged: saving
                      ? null
                      : (agent, value) => setState(() {
                          error = null;
                          if (value == 'inherit') {
                            agentTiers.remove(agent);
                          } else {
                            agentTiers[agent] = value;
                          }
                          if (agentTiers[agent] ==
                              widget.settings['agent_tiers']?[agent]) {
                            changedTiers.remove(agent);
                          } else {
                            changedTiers[agent] = agentTiers[agent] ?? 'usual';
                          }
                        }),
                ),
              ],
              if (local != '*' && widget.settings['original_id'] != null) ...[
                const Divider(height: 32),
                TextField(
                  key: const ValueKey('model-listed-id'),
                  controller: listedId,
                  enabled: !saving,
                  onChanged: (_) => setState(() {
                    error = null;
                    if (!aliasEdited) {
                      alias.text = usageSource == widget.settings['source']
                          ? widget.settings['alias'] ?? ''
                          : widget.configuration['usage_aliases']?[usageSource] ??
                                '';
                    }
                  }),
                  decoration: InputDecoration(
                    labelText: s.listedModelId,
                    hintText: widget.settings['original_id'],
                    floatingLabelBehavior: FloatingLabelBehavior.always,
                    helperText: s.listedModelIdHelp,
                    helperMaxLines: 6,
                  ),
                ),
              ],
              if (widget.settings['inherited_wire']
                  case final String inherited) ...[
                const SizedBox(height: 20),
                TextField(
                  key: const ValueKey('model-wire'),
                  controller: wire,
                  enabled: !saving,
                  onChanged: (_) => setState(() => error = null),
                  decoration: InputDecoration(
                    labelText: s.sentModel,
                    hintText: inherited,
                    floatingLabelBehavior: FloatingLabelBehavior.always,
                    helperText: s.sentModelHelp,
                    helperMaxLines: 8,
                  ),
                ),
              ],
              if (widget.settings['source'] != '*') ...[
                const Divider(height: 32),
                TextField(
                  controller: alias,
                  enabled: !saving,
                  onChanged: (_) => setState(() {
                    aliasEdited = true;
                    error = null;
                  }),
                  decoration: InputDecoration(
                    labelText: s.usageAlias,
                    hintText: usageSource,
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
                    style: TextStyle(
                      color: Theme.of(context).colorScheme.error,
                    ),
                  ),
                ),
            ],
          ),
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
