part of 'project_mcp.dart';

enum _AccountAction { add, renew, select, remove }

typedef _AccountChoice = (_AccountAction, String?);

class _McpAccounts extends StatelessWidget {
  const _McpAccounts(this.name, this.accounts);

  final String name;
  final List<_View> accounts;

  @override
  Widget build(BuildContext context) {
    final strings = context.strings;
    final local = MaterialLocalizations.of(context);
    String stamp(int seconds) {
      final date = DateTime.fromMillisecondsSinceEpoch(seconds * 1000);
      return '${local.formatMediumDate(date)} · ${local.formatTimeOfDay(TimeOfDay.fromDateTime(date))}';
    }

    Widget tile(_View account) {
      final active = account['active'] == true;
      final id = account['id'] as String;
      final label = account['label'] as String;
      final status = switch (account['state']) {
        'waiting' =>
          '${strings.syncRetryAfter} · ${stamp(account['retryAt'] as int)}',
        'unavailable' => strings.subscriptionAccountUnavailable,
        'expired' => strings.mcpExpired,
        _ => stamp(account['at'] as int),
      };
      return ListTile(
        key: ValueKey('mcp-account-$id'),
        selected: active,
        selectedTileColor: Theme.of(context).colorScheme.secondaryContainer,
        selectedColor: Theme.of(context).colorScheme.onSecondaryContainer,
        shape: const RoundedRectangleBorder(borderRadius: MaterialShape.medium),
        leading: Icon(
          active ? CrabforgeSymbols.checkCircle : CrabforgeSymbols.person,
        ),
        title: Text(label.isEmpty ? name : label),
        subtitle: Text(status),
        onTap: active
            ? null
            : () => Navigator.pop(context, (_AccountAction.select, id)),
        trailing: IconButton(
          tooltip: strings.webSignOut,
          onPressed: () => Navigator.pop(context, (_AccountAction.remove, id)),
          icon: const Icon(CrabforgeSymbols.logout),
        ),
      );
    }

    return AlertDialog(
      icon: const Icon(CrabforgeSymbols.manageAccounts),
      title: Text(name),
      scrollable: true,
      content: SizedBox(
        width: 420,
        child: Material(
          type: MaterialType.transparency,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            spacing: MaterialSpacing.small,
            children: accounts.map(tile).toList(),
          ),
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: Text(local.closeButtonLabel),
        ),
        TextButton(
          onPressed: () => Navigator.pop(context, (_AccountAction.renew, null)),
          child: Text(strings.webLogin),
        ),
        FilledButton.tonalIcon(
          onPressed: () => Navigator.pop(context, (_AccountAction.add, null)),
          icon: const Icon(CrabforgeSymbols.add),
          label: Text(strings.mcpAddAccount),
        ),
      ],
    );
  }
}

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
  String? _signingIn;

  @override
  void dispose() {
    if (_signingIn case final revision?) {
      unawaited(api.cancelMcpSignIn(revision: revision));
    }
    super.dispose();
  }

  Future<void> _authorize(_View entry) async {
    final name = entry['name'] as String;
    final revision = entry['revision'] as String;
    final strings = context.strings;
    var adding = false;
    if (entry['sign_in'] == 'connected') {
      late final _View status;
      setState(() => _busy = true);
      try {
        status = jsonDecode(await api.mcpServerAccounts(name: name)) as _View;
      } catch (error) {
        if (mounted) setState(() => _error = error);
        return;
      } finally {
        if (mounted) setState(() => _busy = false);
      }
      if (!mounted) return;
      if (status['revision'] != revision) {
        await _load(api.projectMcpLibrary);
        return;
      }
      final accounts = (status['accounts'] as List).cast<_View>();
      final choice = await showDialog<_AccountChoice>(
        context: context,
        builder: (_) => _McpAccounts(name, accounts),
      );
      if (!mounted || choice == null) return;
      final (action, account) = choice;
      if (account != null) {
        await _load(() async {
          if (action == _AccountAction.remove) {
            await api.signOutMcpServer(
              name: name,
              revision: revision,
              id: account,
            );
          } else {
            await api.selectMcpServerAccount(
              name: name,
              revision: revision,
              id: account,
            );
          }
          return api.projectMcpLibrary();
        });
        return;
      }
      adding = action == _AccountAction.add;
    }
    final server = entry['server'] as _View;
    final endpoint = Uri.parse((server['config'] as _View)['url'] as String);
    var id = '';
    var label = '';
    final labelField = GlobalKey<FormFieldState<String>>();
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        icon: const Icon(CrabforgeSymbols.login),
        title: Text(name),
        scrollable: true,
        content: SizedBox(
          width: 380,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            mainAxisSize: MainAxisSize.min,
            spacing: MaterialSpacing.large,
            children: [
              SelectableText(
                endpoint.origin,
                style: Theme.of(context).textTheme.titleSmall,
              ),
              Text(strings.mcpOAuthHelp),
              if (adding || entry['sign_in'] != 'connected')
                TextFormField(
                  key: labelField,
                  decoration: InputDecoration(
                    labelText: strings.mcpAccountLabel,
                  ),
                  validator: (value) =>
                      adding && (value?.trim().isEmpty ?? true)
                      ? strings.ruleRequired
                      : null,
                  onChanged: (value) => label = value.trim(),
                ),
              TextField(
                decoration: InputDecoration(labelText: strings.mcpOAuthClient),
                autocorrect: false,
                enableSuggestions: false,
                onChanged: (value) => id = value.trim(),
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
            onPressed: () {
              if (labelField.currentState?.validate() ?? true) {
                Navigator.pop(context, true);
              }
            },
            child: Text(strings.webLogin),
          ),
        ],
      ),
    );
    if (!mounted || confirmed != true) return;
    _signingIn = revision;
    await _load(() async {
      try {
        await api.signInMcpServer(
          name: name,
          revision: revision,
          clientId: id.isEmpty ? null : id,
          label: label.isEmpty ? null : label,
        );
      } finally {
        _signingIn = null;
      }
      return api.projectMcpLibrary();
    });
  }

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

  Future<void> _syncDefinitions() async {
    await showDialog<bool>(
      context: context,
      builder: (_) => const BackupDialog(action: BackupAction.syncMcp),
    );
    if (mounted) await _load(api.projectMcpLibrary);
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
                  TextButton.icon(
                    key: const ValueKey('mcp-sync-definitions'),
                    onPressed: _busy ? null : _syncDefinitions,
                    icon: const Icon(CrabforgeSymbols.lock),
                    label: Text(strings.syncMcpDefinitions),
                  ),
                ],
              ),
              if (_busy) const LinearProgressIndicator(),
              if (_signingIn case final revision?)
                Row(
                  children: [
                    Expanded(child: Text(strings.subscriptionPluginBrowser)),
                    TextButton(
                      onPressed: () => api.cancelMcpSignIn(revision: revision),
                      child: Text(strings.cancel),
                    ),
                  ],
                ),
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
                        final connected = entry['sign_in'] == 'connected';
                        return CollectionTile(
                          key: ValueKey(name),
                          grid: grid,
                          title: Text(name),
                          leading: Icon(
                            connected
                                ? CrabforgeSymbols.lock
                                : CrabforgeSymbols.dns,
                          ),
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
                            if (entry['sign_in'] != null)
                              IconButton.filledTonal(
                                key: ValueKey('mcp-oauth-$name'),
                                tooltip: connected
                                    ? strings.webSwitchAccount
                                    : strings.webLogin,
                                icon: Icon(
                                  connected
                                      ? CrabforgeSymbols.manageAccounts
                                      : CrabforgeSymbols.login,
                                ),
                                onPressed: _busy
                                    ? null
                                    : () => _authorize(entry),
                              ),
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
