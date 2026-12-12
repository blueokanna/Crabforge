part of 'project_mcp.dart';

class _ProjectMcpLibrary extends StatefulWidget {
  const _ProjectMcpLibrary({required this.project, required this.agent});

  final String project, agent;

  @override
  State<_ProjectMcpLibrary> createState() => _ProjectMcpLibraryState();
}

class _ProjectMcpLibraryState extends State<_ProjectMcpLibrary> {
  _View? _library;
  Object? _error;
  bool _busy = true;

  @override
  void initState() {
    super.initState();
    _load(api.projectMcpLibrary);
  }

  Future<void> _load(Future<String> Function() run) async {
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final result = jsonDecode(await run()) as _View;
      if (mounted) setState(() => _library = result);
    } catch (error) {
      if (mounted) setState(() => _error = error);
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _addExecutable() async {
    try {
      final executable = await openFile();
      if (mounted && executable != null) {
        await _editServer(command: executable.path);
      }
    } catch (error) {
      if (mounted) setState(() => _error = error);
    }
  }

  Future<void> _edit([_View? entry]) => _editServer(entry: entry);

  Future<void> _editServer({_View? entry, String? command}) async {
    final server = entry?['server'] as _View?;
    final config = server == null
        ? <String, dynamic>{
            'transport': 'stdio',
            'command': command ?? 'path-to-server',
            'args': <String>[],
            if (command != null && widget.agent == 'opencode')
              'opencode_protocol': 'legacy',
          }
        : _View.of(server['config'] as _View);
    final policy = _ServerPolicy(config);
    final result = await showDialog<_View>(
      context: context,
      barrierDismissible: false,
      builder: (_) => _ServerEditor(
        name: entry?['name'] as String?,
        source: const JsonEncoder.withIndent('  ').convert(config),
        policy: policy,
        syntax: 'json',
        save: (name, source) => api.saveMcpLibraryServer(
          name: name,
          source: source,
          revision: entry?['revision'] as String?,
        ),
      ),
    );
    if (mounted && result != null) {
      setState(() {
        _library = result;
        _error = null;
      });
    }
  }

  Future<void> _remove(_View entry) async {
    final strings = context.strings;
    final name = entry['name'] as String;
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(strings.confirmRemove(name)),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context),
            child: Text(strings.cancel),
          ),
          TextButton(
            onPressed: () => Navigator.pop(context, true),
            child: Text(strings.remove),
          ),
        ],
      ),
    );
    if (mounted && confirmed == true) {
      await _load(
        () => api.removeMcpLibraryServer(
          name: name,
          revision: entry['revision'] as String,
        ),
      );
    }
  }

  bool _matches(_View value) =>
      value['project'] == widget.project && value['agent'] == widget.agent;

  @override
  Widget build(BuildContext context) {
    final strings = context.strings;
    final grid = CollectionLayout.of(context).grid;
    final servers = (_library?['servers'] as List?)?.cast<_View>() ?? [];
    final placements = (_library?['placements'] as List?)?.cast<_View>() ?? [];
    final current = {
      for (final placement in placements.where(_matches))
        placement['name'] as String: placement,
    };
    final savedNames = servers.map((entry) => entry['name']).toSet();
    final retained = current.values.where(
      (placement) =>
          !savedNames.contains(placement['name']) &&
          (placement['detail'] != null || placement['status'] == 'conflict'),
    );
    return Dialog(
      key: const ValueKey('project-mcp-library'),
      child: SizedBox(
        width: 760,
        height: 590,
        child: Padding(
          padding: const EdgeInsets.all(20),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              DefaultTextStyle(
                style: Theme.of(context).textTheme.titleLarge!,
                child: EditorHeading(strings.mcpLibrary),
              ),
              SelectableText('${widget.agent} · ${widget.project}'),
              Wrap(
                children: [
                  TextButton.icon(
                    onPressed: _busy ? null : _edit,
                    icon: const Icon(CrabforgeSymbols.add),
                    label: Text(strings.addMcpServer),
                  ),
                  TextButton.icon(
                    onPressed: _busy ? null : _addExecutable,
                    icon: const Icon(CrabforgeSymbols.folderOpen),
                    label: Text(strings.mcpAddExecutable),
                  ),
                  TextButton.icon(
                    onPressed: _busy ? null : () => _load(api.syncMcpLibrary),
                    icon: const Icon(CrabforgeSymbols.sync),
                    label: Text(strings.syncMcpLibrary),
                  ),
                ],
              ),
              if (_busy) const LinearProgressIndicator(),
              Expanded(
                child: CustomScrollView(
                  slivers: [
                    if (_error != null)
                      SliverToBoxAdapter(
                        child: SelectableText(backendError(_error!)),
                      ),
                    if (!_busy && servers.isEmpty)
                      SliverToBoxAdapter(child: Text(strings.noMcpServers)),
                    CollectionSliver.builder(
                      grid: grid,
                      height: 130,
                      itemCount: servers.length,
                      itemBuilder: (context, index) {
                        final entry = servers[index];
                        final name = entry['name'] as String;
                        final server = entry['server'] as _View;
                        final config = server['config'] as _View;
                        final assignments = (server['assignments'] as List)
                            .cast<_View>();
                        final assigned = assignments.any(_matches);
                        final placement = current[name];
                        return CollectionTile(
                          key: ValueKey(name),
                          grid: grid,
                          title: Text(name),
                          leading: const Icon(CrabforgeSymbols.dns),
                          onTap: _busy ? null : () => _edit(entry),
                          detail:
                              config['hidden'] == true &&
                                  placement?['detail'] == null &&
                                  placement?['status'] != 'conflict'
                              ? Text(strings.disabled)
                              : placement == null
                              ? null
                              : Column(
                                  crossAxisAlignment: CrossAxisAlignment.start,
                                  children: [
                                    Text(
                                      strings.ruleStatus(
                                        placement['status'] as String,
                                      ),
                                    ),
                                    if (placement['detail']
                                        case final String detail)
                                      SelectableText(detail),
                                  ],
                                ),
                          actions: [
                            IconButton(
                              onPressed: _busy
                                  ? null
                                  : () => _load(
                                      () => api.assignMcpLibraryServer(
                                        name: name,
                                        project: widget.project,
                                        agent: widget.agent,
                                        enabled: !assigned,
                                        revision: entry['revision'] as String,
                                      ),
                                    ),
                              tooltip: assigned
                                  ? strings.unassignMcpServer
                                  : strings.assignMcpServer,
                              icon: Icon(
                                assigned
                                    ? CrabforgeSymbols.linkOff
                                    : CrabforgeSymbols.link,
                              ),
                            ),
                            IconButton(
                              onPressed: _busy ? null : () => _edit(entry),
                              tooltip: strings.editMcpServer,
                              icon: const Icon(CrabforgeSymbols.edit),
                            ),
                            IconButton(
                              onPressed: _busy ? null : () => _remove(entry),
                              tooltip: strings.remove,
                              icon: const Icon(CrabforgeSymbols.delete),
                            ),
                          ],
                        );
                      },
                    ),
                    if (retained.isNotEmpty)
                      CollectionSliver(
                        grid: grid,
                        height: 130,
                        children: [
                          for (final placement in retained)
                            CollectionTile(
                              grid: grid,
                              leading: const Icon(CrabforgeSymbols.dns),
                              title: Text(placement['name'] as String),
                              detail: SelectableText(
                                placement['detail'] as String? ??
                                    strings.ruleStatus(
                                      placement['status'] as String,
                                    ),
                              ),
                            ),
                        ],
                      ),
                  ],
                ),
              ),
              Align(
                alignment: AlignmentDirectional.centerEnd,
                child: TextButton(
                  onPressed: _busy ? null : () => Navigator.pop(context),
                  child: Text(
                    MaterialLocalizations.of(context).closeButtonLabel,
                  ),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

// Keep the raw transport editor independent of the library's routing policy.
class _ServerPolicy {
  _ServerPolicy(_View config)
    : enabled = config.remove('hidden') != true,
      shared = config.remove('hub') != 'direct',
      keepAlive = config.remove('keep_alive') == true,
      idle = config.remove('idle_timeout')?.toString() ?? '',
      disabled = (config.remove('disabled_tools') as List?)?.join(', ') ?? '';

  bool enabled, shared, keepAlive;
  String idle, disabled;

  String merge(String source) {
    final config = jsonDecode(source) as _View;
    final tools = disabled
        .split(RegExp(r'[,，\s]+'))
        .where((s) => s.isNotEmpty)
        .toSet();
    return jsonEncode({
      ...config,
      if (!enabled) 'hidden': true,
      if (!shared) 'hub': 'direct',
      if (tools.isNotEmpty) 'disabled_tools': tools.toList(),
      if (keepAlive) 'keep_alive': true,
      if (!keepAlive && idle.trim().isNotEmpty)
        'idle_timeout': int.parse(idle.trim()),
    });
  }
}

class _PolicyFields extends StatefulWidget {
  const _PolicyFields({required this.policy, required this.busy});
  final _ServerPolicy policy;
  final bool busy;

  @override
  State<_PolicyFields> createState() => _PolicyFieldsState();
}

class _PolicyFieldsState extends State<_PolicyFields> {
  @override
  Widget build(BuildContext context) {
    final strings = context.strings;
    final policy = widget.policy;
    Widget toggle(String label, bool value, ValueChanged<bool> update) =>
        SwitchListTile.adaptive(
          title: Text(label),
          contentPadding: EdgeInsets.zero,
          value: value,
          onChanged: widget.busy
              ? null
              : (value) => setState(() => update(value)),
        );
    return Column(
      children: [
        toggle(
          strings.pluginEnabled,
          policy.enabled,
          (v) => policy.enabled = v,
        ),
        toggle(strings.mcpShared, policy.shared, (v) => policy.shared = v),
        if (policy.shared) ...[
          toggle(
            strings.mcpKeepAlive,
            policy.keepAlive,
            (v) => policy.keepAlive = v,
          ),
          if (!policy.keepAlive)
            TextFormField(
              key: const ValueKey('mcp-idle'),
              initialValue: policy.idle,
              onChanged: (value) => policy.idle = value,
              enabled: !widget.busy,
              keyboardType: TextInputType.number,
              decoration: InputDecoration(
                labelText: strings.mcpIdle,
                hintText: '600',
              ),
            ),
        ],
        TextFormField(
          key: const ValueKey('mcp-disabled-tools'),
          enabled: !widget.busy,
          initialValue: policy.disabled,
          onChanged: (value) => policy.disabled = value,
          autocorrect: false,
          enableSuggestions: false,
          decoration: InputDecoration(
            labelText: strings.mcpDisabledTools,
            hintText: 'write_file, delete_file',
          ),
        ),
      ],
    );
  }
}
