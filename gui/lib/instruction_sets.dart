import 'dart:math';

import 'package:file_selector/file_selector.dart';
import 'package:flutter/material.dart';

import 'appearance.dart';
import 'backend_error.dart';
import 'backup_dialog.dart';
import 'collection_view.dart';
import 'language.dart';
import 'library_query.dart';
import 'material_symbols.dart';
import 'src/rust/api.dart' as api;

const _clients = {
  'claude': 'Claude Code',
  'codex': 'Codex',
  'agy': 'Antigravity · agy',
  'dsh': 'DeepSeek Harness',
  'grok': 'Grok Build',
  'omp': 'Oh My Pi',
  'opencode': 'OpenCode',
  'pi': 'Pi',
  'qoder': 'Qoder',
  'qoder-cn': 'Qoder CN',
  'qwen': 'Qwen Code',
};

bool supportsUserInstructions(String agent) =>
    agent == 'antigravity' || _clients.containsKey(agent);

class InstructionSets extends StatefulWidget {
  const InstructionSets({super.key, required this.agent});
  final String agent;

  @override
  State<InstructionSets> createState() => _InstructionSetsState();
}

class _InstructionSetsState extends State<InstructionSets> {
  LibraryResult? _view;
  String? _error;
  bool _busy = false;
  String get _agent => widget.agent == 'antigravity' ? 'agy' : widget.agent;
  String get _revision => _view!['revision'] as String;
  List<LibraryResult> get _sets =>
      (_view?['sets'] as List?)?.cast<LibraryResult>() ?? const [];

  @override
  void initState() {
    super.initState();
    _refresh();
  }

  Future<void> _perform(Future<void> Function() task) async {
    if (_busy) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await task();
    } catch (failure) {
      if (mounted) setState(() => _error = backendError(failure));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _refresh([Future<String> Function()? work]) =>
      _perform(() async {
        final view = await decodeLibraryResult(
          await (work ?? api.instructionSets)(),
        );
        if (mounted) setState(() => _view = view);
      });

  Future<void> _edit({LibraryResult? entry, bool extra = false}) async {
    final result = await showDialog<String>(
      context: context,
      barrierDismissible: false,
      builder: (_) => _Editor(
        entry: entry,
        agent: _agent,
        revision: _revision,
        ids: _sets.map((row) => row['id'] as String).toSet(),
        extra: extra ? (_view!['extra'][_agent] as String? ?? '') : null,
      ),
    );
    if (mounted && result != null) await _refresh(() async => result);
  }

  Future<void> _sync() async {
    await showDialog<bool>(
      context: context,
      builder: (_) => const BackupDialog(action: BackupAction.syncInstructions),
    );
    if (mounted) await _refresh();
  }

  Future<void> _remove(String id, String name) async {
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(context.strings.confirmRemove(name)),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context),
            child: Text(context.strings.cancel),
          ),
          FilledButton(
            onPressed: () => Navigator.pop(context, true),
            child: Text(context.strings.remove),
          ),
        ],
      ),
    );
    if (mounted && confirmed == true) {
      await _refresh(
        () => api.removeInstructionSet(id: id, revision: _revision),
      );
    }
  }

  Future<void> _preview() async {
    LibraryResult? preview;
    await _perform(() async {
      preview = await decodeLibraryResult(
        await api.composeInstructions(agent: _agent),
      );
    });
    final result = preview;
    if (!mounted || result == null) return;
    final strings = context.strings;
    final text = result['text'] as String;
    final sources = (result['files'] as List).cast<String>();
    var follow = result['following'] == true && sources.isNotEmpty;
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text('${strings.memorySyncPreview} · ${_clients[_agent]}'),
        scrollable: true,
        content: SizedBox(
          width: 600,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            spacing: MaterialSpacing.medium,
            children: [
              SelectableText(
                result['path'] as String,
                style: Theme.of(context).textTheme.bodySmall,
              ),
              if (_agent == 'agy') Text(strings.antigravitySharedInstructions),
              if (sources.isNotEmpty) ...[
                SelectableText(
                  sources.join('\n'),
                  style: Theme.of(context).textTheme.bodySmall,
                ),
                StatefulBuilder(
                  builder: (context, update) => SwitchListTile(
                    contentPadding: EdgeInsets.zero,
                    key: const ValueKey('instruction-follow'),
                    title: Text(strings.followInstructions),
                    value: follow,
                    onChanged: (value) => update(() => follow = value),
                  ),
                ),
              ],
              const Divider(),
              SelectableText(text.isEmpty ? strings.noInstructions : text),
            ],
          ),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context),
            child: Text(strings.cancel),
          ),
          FilledButton(
            onPressed: text.isEmpty ? null : () => Navigator.pop(context, true),
            child: Text(strings.publishInstructions),
          ),
        ],
      ),
    );
    if (!mounted || confirmed != true) return;
    await _perform(() async {
      await api.composeInstructions(
        agent: _agent,
        revision: result['revision'] as String,
        follow: follow,
      );
      if (mounted) Navigator.pop(context, true);
    });
  }

  Widget _tile(LibraryResult entry, int index, bool grid) {
    final id = entry['id'] as String;
    final name = (entry['name'] as String).isEmpty
        ? id
        : entry['name'] as String;
    final strings = context.strings;
    final clients = (entry['agents'] as List)
        .map((a) => _clients[a])
        .join(' · ');
    final active = entry['on'] == true;
    final moveUp = index > 0 && _sets[index - 1]['id'] != 'default';
    Widget move(bool up) => IconButton(
      tooltip: up ? strings.moveEarlier : strings.moveLater,
      onPressed: _busy || (up ? !moveUp : index + 1 == _sets.length)
          ? null
          : () => _refresh(
              () => api.moveInstructionSet(id: id, up: up, revision: _revision),
            ),
      icon: Icon(
        up ? CrabforgeSymbols.arrowUpward : CrabforgeSymbols.arrowDownward,
      ),
    );
    return CollectionTile(
      key: ValueKey('instruction-$id'),
      grid: grid,
      leading: Icon(
        entry['file'] != null
            ? CrabforgeSymbols.link
            : active
            ? CrabforgeSymbols.checkCircle
            : CrabforgeSymbols.article,
      ),
      title: Text(
        '${index + 1}. $name',
        maxLines: 2,
        overflow: TextOverflow.ellipsis,
      ),
      detail: Text(
        [
          id,
          if (!active) strings.disabled,
          if (clients.isNotEmpty) clients,
        ].join(' · '),
        maxLines: 3,
        overflow: TextOverflow.ellipsis,
      ),
      onTap: _busy ? null : () => _edit(entry: entry),
      actions: [
        if (id != 'default' && _sets.length > 1) ...[move(true), move(false)],
        IconButton(
          tooltip: strings.editInstructionSet,
          onPressed: _busy ? null : () => _edit(entry: entry),
          icon: const Icon(CrabforgeSymbols.edit),
        ),
        if (id != 'default')
          IconButton(
            tooltip: strings.remove,
            onPressed: _busy ? null : () => _remove(id, name),
            icon: const Icon(CrabforgeSymbols.delete),
          ),
      ],
    );
  }

  @override
  Widget build(BuildContext context) {
    final strings = context.strings;
    final theme = Theme.of(context);
    final grid = CollectionLayout.of(context).grid;
    final ready = !_busy && _view != null;
    final sets = _sets;
    return PopScope(
      canPop: !_busy,
      child: Dialog(
        child: SizedBox(
          width: 760,
          height: 590,
          child: Padding(
            padding: const EdgeInsets.all(MaterialSpacing.inset),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                DefaultTextStyle(
                  style: theme.textTheme.titleLarge!,
                  child: EditorHeading(strings.instructionSets),
                ),
                if (_busy) const LinearProgressIndicator(),
                Expanded(
                  child: CustomScrollView(
                    slivers: [
                      SliverToBoxAdapter(
                        child: Padding(
                          padding: const EdgeInsets.symmetric(
                            vertical: MaterialSpacing.small,
                          ),
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            spacing: MaterialSpacing.small,
                            children: [
                              Text(
                                _clients[_agent]!,
                                style: theme.textTheme.titleMedium?.copyWith(
                                  color: theme.colorScheme.primary,
                                ),
                              ),
                              Text(strings.instructionSetHelp),
                              if ((_view?['following'] as List?)?.contains(
                                    _agent,
                                  ) ==
                                  true)
                                TextButton.icon(
                                  key: const ValueKey(
                                    'instruction-stop-following',
                                  ),
                                  onPressed: ready
                                      ? () => _refresh(
                                          () => api.stopFollowingInstructions(
                                            agent: _agent,
                                            revision: _revision,
                                          ),
                                        )
                                      : null,
                                  icon: const Icon(CrabforgeSymbols.linkOff),
                                  label: Text(
                                    strings.stopFollowingInstructions,
                                  ),
                                ),
                              Wrap(
                                spacing: MaterialSpacing.small,
                                children: [
                                  FilledButton.tonalIcon(
                                    onPressed: ready ? () => _edit() : null,
                                    icon: const Icon(CrabforgeSymbols.add),
                                    label: Text(strings.addInstructionSet),
                                  ),
                                  TextButton.icon(
                                    onPressed: ready
                                        ? () => _edit(extra: true)
                                        : null,
                                    icon: const Icon(
                                      CrabforgeSymbols.editSquare,
                                    ),
                                    label: Text(strings.instructionExtra),
                                  ),
                                  TextButton.icon(
                                    key: const ValueKey(
                                      'resource-sync-definitions',
                                    ),
                                    onPressed: ready ? _sync : null,
                                    icon: const Icon(CrabforgeSymbols.sync),
                                    label: Text(strings.syncInstructions),
                                  ),
                                ],
                              ),
                              if (sets.isEmpty && ready)
                                Text(strings.noAgentResources),
                            ],
                          ),
                        ),
                      ),
                      CollectionSliver.builder(
                        grid: grid,
                        height: 160,
                        itemCount: sets.length,
                        itemBuilder: (_, i) => _tile(sets[i], i, grid),
                      ),
                    ],
                  ),
                ),
                if (_error case final String error)
                  Text(
                    error,
                    maxLines: 3,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(color: theme.colorScheme.error),
                  ),
                Wrap(
                  alignment: WrapAlignment.end,
                  spacing: MaterialSpacing.small,
                  children: [
                    IconButton(
                      tooltip: strings.reload,
                      onPressed: _busy ? null : _refresh,
                      icon: const Icon(CrabforgeSymbols.refresh),
                    ),
                    TextButton(
                      onPressed: _busy ? null : () => Navigator.pop(context),
                      child: Text(
                        MaterialLocalizations.of(context).closeButtonLabel,
                      ),
                    ),
                    FilledButton(
                      onPressed: ready ? _preview : null,
                      child: Text(strings.memorySyncPreview),
                    ),
                  ],
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class _Editor extends StatefulWidget {
  const _Editor({
    required this.agent,
    required this.entry,
    required this.revision,
    required this.ids,
    required this.extra,
  });
  final String agent, revision;
  final Set<String> ids;
  final LibraryResult? entry;
  final String? extra;

  @override
  State<_Editor> createState() => _EditorState();
}

class _EditorState extends State<_Editor> {
  static final _valid = RegExp(r'^[a-zA-Z0-9][a-zA-Z0-9_.-]{0,127}$');
  late final _id = TextEditingController(
    text: widget.entry?['id'] as String? ?? _newId(),
  );
  late final _name = TextEditingController(
    text: widget.entry?['name'] as String?,
  );
  late final _text = TextEditingController(
    text: widget.extra ?? widget.entry?['text'] as String?,
  );
  late final _file = TextEditingController(
    text: widget.entry?['file'] as String?,
  );
  late bool _linked = widget.entry?['file'] != null;
  late final _agents = Set<String>.from(
    widget.entry?['agents'] ?? [widget.agent],
  );
  late bool _enabled = widget.entry?['on'] as bool? ?? true;
  bool _busy = false;
  String? _error;

  String _newId() {
    final random = Random.secure();
    return 'set-${List.generate(8, (_) => random.nextInt(256).toRadixString(16).padLeft(2, '0')).join()}';
  }

  @override
  void dispose() {
    _id.dispose();
    _name.dispose();
    _text.dispose();
    _file.dispose();
    super.dispose();
  }

  Future<void> _save() async {
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final result = widget.extra != null
          ? await api.saveInstructionExtra(
              agent: widget.agent,
              text: _text.text,
              revision: widget.revision,
            )
          : await api.saveInstructionSet(
              id: _id.text,
              name: _name.text,
              text: _linked ? '' : _text.text,
              file: _linked ? _file.text.trim() : null,
              enabled: _enabled,
              agents: _agents.toList(),
              revision: widget.revision,
            );
      if (mounted) Navigator.pop(context, result);
    } catch (failure) {
      if (mounted) {
        setState(() {
          _busy = false;
          _error = backendError(failure);
        });
      }
    }
  }

  Future<void> _chooseSource() async {
    try {
      final file = await openFile(
        acceptedTypeGroups: const [
          XTypeGroup(
            label: 'Markdown',
            extensions: ['md', 'markdown', 'mdx', 'txt'],
          ),
        ],
      );
      if (mounted && file != null) setState(() => _file.text = file.path);
    } catch (error) {
      if (mounted) setState(() => _error = backendError(error));
    }
  }

  @override
  Widget build(BuildContext context) {
    final strings = context.strings;
    final extra = widget.extra != null;
    final create = widget.entry == null;
    final invalid =
        !_valid.hasMatch(_id.text) || (create && widget.ids.contains(_id.text));
    final canSave =
        extra ||
        (!invalid &&
            (_id.text == 'default' || _name.text.trim().isNotEmpty) &&
            (!_linked || _file.text.trim().isNotEmpty));
    return PopScope(
      canPop: !_busy,
      child: AlertDialog(
        scrollable: true,
        title: Text(
          extra
              ? '${strings.instructionExtra} · ${_clients[widget.agent]}'
              : create
              ? strings.addInstructionSet
              : strings.editInstructionSet,
        ),
        content: SizedBox(
          width: 540,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            spacing: MaterialSpacing.medium,
            children: [
              if (!extra) ...[
                TextField(
                  key: const ValueKey('instruction-set-name'),
                  controller: _name,
                  enabled: !_busy,
                  autofocus: create,
                  onChanged: (_) => setState(() {}),
                  decoration: InputDecoration(
                    labelText: strings.agentResourceName,
                  ),
                ),
                TextField(
                  key: const ValueKey('instruction-set-id'),
                  controller: _id,
                  enabled: !_busy && create,
                  onChanged: (_) => setState(() {}),
                  decoration: InputDecoration(
                    labelText: 'ID',
                    errorText: invalid ? strings.instructionSetIdHelp : null,
                    errorMaxLines: 4,
                  ),
                ),
                SwitchListTile(
                  contentPadding: EdgeInsets.zero,
                  value: _enabled,
                  onChanged: _busy
                      ? null
                      : (value) => setState(() => _enabled = value),
                  title: Text(strings.pluginEnabled),
                ),
                Wrap(
                  spacing: MaterialSpacing.small,
                  runSpacing: MaterialSpacing.compact,
                  children: [
                    for (final client in _clients.entries)
                      FilterChip(
                        key: ValueKey('instruction-client-${client.key}'),
                        label: Text(client.value),
                        selected: _agents.contains(client.key),
                        onSelected: _busy
                            ? null
                            : (active) => setState(() {
                                if (active) {
                                  _agents.add(client.key);
                                } else {
                                  _agents.remove(client.key);
                                }
                              }),
                      ),
                  ],
                ),
                SwitchListTile(
                  key: const ValueKey('instruction-link'),
                  contentPadding: EdgeInsets.zero,
                  title: Text(strings.linkInstructions),
                  value: _linked,
                  onChanged: _busy
                      ? null
                      : (value) => setState(() => _linked = value),
                ),
              ],
              if (_linked) ...[
                TextField(
                  key: const ValueKey('instruction-source'),
                  controller: _file,
                  enabled: !_busy,
                  onChanged: (_) => setState(() {}),
                  decoration: InputDecoration(
                    labelText: strings.subagentChooseFile,
                    suffixIcon: IconButton(
                      tooltip: strings.chooseClientConfig,
                      onPressed: _busy ? null : _chooseSource,
                      icon: const Icon(CrabforgeSymbols.folderOpen),
                    ),
                  ),
                ),
                Text(
                  strings.linkedInstructionsHelp,
                  style: Theme.of(context).textTheme.bodySmall,
                ),
              ] else
                TextField(
                  key: const ValueKey('instruction-set-text'),
                  controller: _text,
                  enabled: !_busy,
                  minLines: 5,
                  maxLines: 12,
                  decoration: const InputDecoration(labelText: 'Markdown'),
                ),
              if (_error case final String error)
                SelectableText(
                  error,
                  style: TextStyle(color: Theme.of(context).colorScheme.error),
                ),
            ],
          ),
        ),
        actions: [
          TextButton(
            onPressed: _busy ? null : () => Navigator.pop(context),
            child: Text(strings.cancel),
          ),
          FilledButton(
            onPressed: !_busy && canSave ? _save : null,
            child: Text(strings.save),
          ),
        ],
      ),
    );
  }
}
