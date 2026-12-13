import 'dart:convert';
import 'dart:io';

import 'package:file_selector/file_selector.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import 'backend_error.dart';
import 'backup_dialog.dart';
import 'editors.dart' show GroupStrategy;
import 'language.dart';
import 'material_symbols.dart';
import 'model_picker.dart';
import 'src/rust/api.dart' as api;

typedef _KeyRow = Map<String, dynamic>;

class GatewayKeys extends StatefulWidget {
  const GatewayKeys({
    super.key,
    required this.models,
    this.portal,
    this.routingPlugins = const [],
  });
  final List<String> routingPlugins;
  final List<String> models;
  final Uri? portal;

  @override
  State<GatewayKeys> createState() => _GatewayKeysState();
}

class _GatewayKeysState extends State<GatewayKeys> {
  List<_KeyRow> rows = const [];
  List<_KeyRow> groups = const [];
  bool managingGroups = false;
  String? error;
  bool busy = false;

  Future<void> transfer(BackupAction action) async {
    if (busy) return;
    setState(() {
      busy = true;
      error = null;
    });
    try {
      const types = [
        XTypeGroup(label: 'Crabforge', extensions: ['crabforge-backup']),
      ];
      String? path;
      if (action == BackupAction.exportGroups) {
        path = (await getSaveLocation(
          suggestedName: 'groups.crabforge-backup',
          acceptedTypeGroups: types,
        ))?.path;
      } else if (action == BackupAction.importGroups) {
        path = (await openFile(acceptedTypeGroups: types))?.path;
      }
      if (!mounted || (path == null && action != BackupAction.syncGroups)) {
        return;
      }
      await showDialog<bool>(
        context: context,
        barrierDismissible: false,
        builder: (_) => BackupDialog(action: action, path: path),
      );
    } catch (e) {
      error = backendError(e);
      return;
    } finally {
      if (mounted) setState(() => busy = false);
    }
    if (mounted) await run('list');
  }

  @override
  void initState() {
    super.initState();
    run('list');
  }

  Future<void> run(String action, [_KeyRow? row, String? value]) async {
    if (busy) return;
    setState(() {
      busy = true;
      error = null;
    });
    try {
      Future<dynamic> request(String operation, {_KeyRow? changes}) async =>
          jsonDecode(
            await api.manageGatewayKeys(
              action: operation,
              id: row?['id'] ?? '',
              name: changes?['name'] ?? row?['name'] ?? '',
              models: List<String>.from(changes?['models'] ?? []),
              accounts: List<String>.from(changes?['accounts'] ?? []),
              mcp: List<String>.from(changes?['mcp'] ?? []),
              credential: changes?['credential'],
            ),
          );
      if (action == 'limits') {
        final entries = (await request('directory') as List).cast<_KeyRow>();
        if (!mounted) return;
        final update = await showDialog<_KeyRow>(
          context: context,
          builder: (_) => _LimitDialog(
            row: row!,
            models: widget.models.where((m) => !m.startsWith('group/')),
            accounts: entries
                .where((e) => e['on'] == true)
                .map((e) => e['pin'])
                .whereType<String>(),
          ),
        );
        if (update == null || !mounted) return;
        await api.gatewayKeyLimit(
          id: row!['id'],
          period: update['period'],
          tokens: update['tokens'],
          cost: update['cost'],
          countCache: update['cache'] ?? false,
          scope: api.GatewayLimitScope(
            models: List<String>.from(update['models'] ?? []),
            index: update['index'],
            account: update['account'],
            window: update['window'],
            stopAt: update['stopAt'],
          ),
        );
      } else if (action == 'aliases') {
        final models = List<String>.from(await request('alias-targets'));
        if (!mounted) return;
        final saved = await showDialog<bool>(
          context: context,
          builder: (_) => _Aliases(
            initial: Map<String, String>.from(row!['aliases'] ?? {}),
            models: models,
            save: (names) async {
              await request('aliases', changes: {'name': jsonEncode(names)});
            },
          ),
        );
        if (saved != true || !mounted) return;
      } else if (action != 'list') {
        final strings = context.strings;
        final material = MaterialLocalizations.of(context);
        _KeyRow? changes;
        if (value != null) {
          changes = {'name': value};
        } else if (action == 'sessions' || action == 'concurrency') {
          final sessions = action == 'sessions';
          final cap = await showDialog<int>(
            context: context,
            builder: (_) => _TrafficLimit(
              title: sessions ? strings.keySessions : strings.keyConcurrency,
              help: sessions
                  ? strings.keySessionsHelp
                  : strings.keyConcurrencyHelp,
              initial: row![sessions ? 'maxSessions' : 'maxConcurrency'] ?? 0,
            ),
          );
          if (cap == null || !mounted) return;
          changes = {'name': '$cap'};
        } else if (action == 'remove' || action == 'group-remove') {
          final label = strings.remove;
          final confirmed = await showDialog<bool>(
            context: context,
            builder: (ctx) => AlertDialog(
              title: Text(strings.confirmRemove(row!['name'])),
              actions: [
                TextButton(
                  onPressed: () => Navigator.pop(ctx),
                  child: Text(strings.cancel),
                ),
                FilledButton(
                  onPressed: () => Navigator.pop(ctx, true),
                  child: Text(label),
                ),
              ],
            ),
          );
          if (confirmed != true || !mounted) return;
        } else if (![
          'on',
          'off',
          'quotas-on',
          'quotas-off',
          'memory-on',
          'memory-off',
          'kinds-chat',
          'kinds-all',
        ].contains(action)) {
          final accounts = <String>[];
          if (action == 'accounts' ||
              action == 'add' ||
              action.startsWith('group-')) {
            final entries = await request('directory') as List;
            for (final account in entries.cast<_KeyRow>()) {
              if (account['on'] == true && account['pin'] is String) {
                accounts.add(account['pin']);
              }
            }
            if (!action.startsWith('group-')) {
              accounts.addAll(groups.map((g) => '@${g['name']}'));
            }
          }
          final servers = action == 'add' || action == 'mcp'
              ? List<String>.from(await request('mcp-servers'))
              : <String>[];
          if (!mounted) return;
          changes = await showDialog<_KeyRow>(
            context: context,
            builder: (_) => _Editor(
              action: action,
              row: row,
              models: widget.models,
              accounts: accounts,
              servers: servers,
              issuers: rows
                  .where((r) => r['issues'] == true && r['enabled'] == true)
                  .toList(),
            ),
          );
          if (changes == null || !mounted) return;
        }
        final result = changes?['ttl'] != null
            ? jsonDecode(
                await api.issueGatewayKey(
                  request: api.GatewayIssue(
                    name: changes!['name'],
                    issuer: changes['issuer'],
                    ttl: changes['ttl'],
                    readOnly: changes['readOnly'],
                    models: List<String>.from(changes['models']),
                    accounts: List<String>.from(changes['accounts']),
                    mcp: List<String>.from(changes['mcp']),
                    tokens: changes['tokens'],
                    cost: changes['cost'],
                  ),
                ),
              )
            : await request(
                action == 'add' && changes?['readOnly'] == true
                    ? 'add-read-only'
                    : action,
                changes: changes,
              );
        if (!mounted) return;
        if (result is _KeyRow && result['key'] is String) {
          final secret = result['key'] as String;
          await showDialog<void>(
            context: context,
            barrierDismissible: false,
            builder: (ctx) => AlertDialog(
              scrollable: true,
              title: Text(result['name']),
              content: SizedBox(
                width: 440,
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(strings.keyOnce),
                    const SizedBox(height: 16),
                    SelectableText(secret),
                  ],
                ),
              ),
              actions: [
                TextButton(
                  onPressed: () => Navigator.pop(ctx),
                  child: Text(material.closeButtonLabel),
                ),
                FilledButton.icon(
                  icon: const Icon(CrabforgeSymbols.contentCopy),
                  label: Text(strings.copyKey),
                  onPressed: () async {
                    await Clipboard.setData(ClipboardData(text: secret));
                    if (ctx.mounted && mounted) {
                      Navigator.pop(ctx);
                      ScaffoldMessenger.of(context).showSnackBar(
                        SnackBar(content: Text(strings.keyCopied)),
                      );
                    }
                  },
                ),
              ],
            ),
          );
        }
      }
      rows = (await request('list') as List).cast<_KeyRow>();
      groups = (await request('groups') as List).cast<_KeyRow>();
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
    return PopScope(
      canPop: !busy,
      child: AlertDialog(
        title: Text(managingGroups ? s.keyGroups : s.gatewayKeys),
        content: SizedBox(
          width: 560,
          height: 380,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              if (widget.portal case final Uri portal when !managingGroups)
                Row(
                  children: [
                    Expanded(child: SelectableText(portal.toString())),
                    IconButton(
                      tooltip: material.copyButtonLabel,
                      icon: const Icon(CrabforgeSymbols.contentCopy),
                      onPressed: () => Clipboard.setData(
                        ClipboardData(text: portal.toString()),
                      ),
                    ),
                  ],
                ),
              if (!managingGroups) Text(s.keyScopeHelp),
              if (busy && ModalRoute.isCurrentOf(context) == true)
                const LinearProgressIndicator(),
              if (error != null)
                SelectableText(
                  error!,
                  style: TextStyle(color: Theme.of(context).colorScheme.error),
                ),
              if (managingGroups)
                Expanded(
                  child: ListView.builder(
                    itemCount: groups.length,
                    itemBuilder: (_, index) {
                      final group = groups[index];
                      return ListTile(
                        title: Text(group['name']),
                        subtitle: Text((group['accounts'] as List).join(', ')),
                        onTap: busy ? null : () => run('group-set', group),
                        trailing: IconButton(
                          tooltip: s.remove,
                          onPressed: busy
                              ? null
                              : () => run('group-remove', group),
                          icon: const Icon(CrabforgeSymbols.delete),
                        ),
                      );
                    },
                  ),
                )
              else
                Expanded(
                  child: ListView.builder(
                    itemCount: rows.length,
                    findChildIndexCallback: (key) {
                      final index = rows.indexWhere(
                        (row) => ValueKey(row['id']) == key,
                      );
                      return index < 0 ? null : index;
                    },
                    itemBuilder: (_, index) {
                      final row = rows[index];
                      final expiry = DateTime.tryParse(row['expires'] ?? '')
                          ?.toLocal();
                      final expired =
                          expiry != null && !expiry.isAfter(DateTime.now());
                      final enabled = row['enabled'] == true && !expired;
                      final parent = rows
                          .where((r) => r['id'] == row['issuer'])
                          .firstOrNull;
                      final inheritedAccess = parent?['readOnly'] == true;
                      final forcedMasking = parent?['redact'] == 'on';
                      final readOnly =
                          inheritedAccess || row['readOnly'] == true;
                      final canDelegate = expiry == null && !readOnly;
                      return ExpansionTile(
                        trailing: const ExpansionArrow(),
                        key: ValueKey(row['id']),
                        title: Text(row['name']),
                        subtitle: Text(
                          [
                            '••••${row['suffix']}  ·  ${row['id']}',
                            if (readOnly) s.keyReadOnly,
                            if (row['issues'] == true) s.keyIssuer,
                            if (expiry != null)
                              '${s.keyExpiry} · ${material.formatMediumDate(expiry)} ${material.formatTimeOfDay(TimeOfDay.fromDateTime(expiry))}',
                            if (parent != null)
                              '${s.keyParent} · ${parent['name']} · ••••${parent['suffix']}',
                            if (row['admin'] == 'any' ||
                                row['admin'] == 'local')
                              s.keyAdmin,
                          ].join('\n'),
                        ),
                        leading: Switch(
                          value: enabled,
                          onChanged: busy || expired
                              ? null
                              : (v) => run(v ? 'on' : 'off', row),
                        ),
                        children: [
                          SwitchListTile(
                            title: Text(s.keyReadOnly),
                            subtitle: Text(s.keyReadOnlyHelp),
                            value: readOnly,
                            onChanged: busy || expired || inheritedAccess
                                ? null
                                : (v) => run(
                                    'access',
                                    row,
                                    v ? 'read-only' : 'full',
                                  ),
                          ),
                          _KeyChoice(
                            label: s.requestRedaction,
                            value: forcedMasking
                                ? 'on'
                                : row['redact'] ?? 'follow',
                            choices: {
                              'follow': s.keyFollow,
                              'on': s.pluginEnabled,
                              'off': s.disabled,
                            },
                            onChanged: busy || expired || forcedMasking
                                ? null
                                : (v) => run('redact', row, v),
                          ),
                          _KeyChoice(
                            label: s.routingStrategy,
                            value: row['routing'] ?? 'follow',
                            choices: {
                              'follow': parent == null
                                  ? s.keyRoutingFollow
                                  : s.keyParent,
                              for (final mode in <GroupStrategy>{
                                ...GroupStrategy.values,
                                ...widget.routingPlugins.map(GroupStrategy.new),
                                if (row['routing'] case final String id
                                    when id.contains('/'))
                                  GroupStrategy(id),
                              })
                                if (mode != GroupStrategy.manual)
                                  (mode == GroupStrategy.small
                                      ? 'fit'
                                      : mode.wire): mode.label(
                                    context,
                                  ),
                            },
                            onChanged: busy || expired || readOnly
                                ? null
                                : (v) => run('routing', row, v),
                          ),
                          _KeyChoice(
                            label: s.keyServiceTier,
                            value: row['serviceTier'] ?? 'follow',
                            choices: {
                              'follow': s.keyTierFollow,
                              'standard': s.keyTierStandard,
                              'priority': 'Fast · priority',
                              'ultrafast': 'Ultra Fast · ultrafast',
                            },
                            onChanged: busy || expired || readOnly
                                ? null
                                : (v) => run('tier', row, v),
                          ),
                          ListTile(
                            title: Text(s.keyAliases),
                            subtitle: Text(
                              (row['aliases'] as Map?)?.isNotEmpty == true
                                  ? (row['aliases'] as Map).keys.join(', ')
                                  : s.keyAliasesHelp,
                              maxLines: 3,
                              overflow: TextOverflow.ellipsis,
                            ),
                            trailing: const Icon(CrabforgeSymbols.edit),
                            onTap: busy || expired || readOnly
                                ? null
                                : () => run('aliases', row),
                          ),
                          ListTile(
                            title: Text(s.keyLimits),
                            subtitle: Text(
                              (row['limits'] as List).isEmpty
                                  ? parent == null
                                        ? s.keyAll
                                        : s.keyParent
                                  : (row['limits'] as List)
                                        .map((v) => v['window'])
                                        .join(' · '),
                            ),
                            trailing: const Icon(CrabforgeSymbols.tune),
                            onTap: busy ? null : () => run('limits', row),
                          ),
                          for (final (action, title) in [
                            ('models', s.models),
                            ('accounts', s.keyAccounts),
                            ('mcp', s.mcpLibrary),
                          ])
                            ListTile(
                              title: Text(title),
                              subtitle: Text(
                                (row[action] as List).isEmpty
                                    ? parent == null
                                          ? s.keyAll
                                          : s.keyParent
                                    : (row[action] as List).join(', '),
                                maxLines: 3,
                                overflow: TextOverflow.ellipsis,
                              ),
                              trailing: const Icon(CrabforgeSymbols.edit),
                              onTap: busy ? null : () => run(action, row),
                            ),
                          for (final (action, field, label) in [
                            ('concurrency', 'maxConcurrency', s.keyConcurrency),
                            ('sessions', 'maxSessions', s.keySessions),
                          ])
                            ListTile(
                              title: Text(label),
                              subtitle: Text(
                                [
                                  (row[field] ?? 0) > 0
                                      ? '${row[field]}'
                                      : s.keyAll,
                                  if ((parent?[field] ?? 0) > 0)
                                    '${s.keyParent} · ${parent![field]}',
                                ].join('   /   '),
                              ),
                              trailing: const Icon(CrabforgeSymbols.edit),
                              onTap: busy || expired
                                  ? null
                                  : () => run(action, row),
                            ),
                          SwitchListTile(
                            title: Text(s.keyChatOnly),
                            value: row['kinds'] == 'chat',
                            onChanged: busy
                                ? null
                                : (v) =>
                                      run(v ? 'kinds-chat' : 'kinds-all', row),
                          ),
                          SwitchListTile(
                            title: Text(s.keyShareQuotas),
                            value: row['quotas'] == true,
                            onChanged: busy
                                ? null
                                : (v) =>
                                      run(v ? 'quotas-on' : 'quotas-off', row),
                          ),
                          if (canDelegate)
                            SwitchListTile(
                              title: Text(s.keyShareMemory),
                              value: row['memory'] == true,
                              onChanged: busy
                                  ? null
                                  : (v) => run(
                                      v ? 'memory-on' : 'memory-off',
                                      row,
                                    ),
                            ),
                          if (canDelegate)
                            SwitchListTile(
                              title: Text(s.keyIssuer),
                              subtitle: Text(s.keyIssuerHelp),
                              value: row['issues'] == true,
                              onChanged: busy
                                  ? null
                                  : (v) => run('issuer', row, v ? 'on' : 'off'),
                            ),
                          if (canDelegate)
                            _KeyChoice(
                              label: s.keyAdmin,
                              help: s.keyAdminHelp,
                              value: row['admin'] ?? 'off',
                              choices: {
                                'off': s.disabled,
                                'local': s.keyAdminLocal,
                                'any': s.keyAdminAny,
                              },
                              onChanged: busy
                                  ? null
                                  : (v) => run('admin', row, v),
                            ),
                          Wrap(
                            spacing: 8,
                            children: [
                              if (rows.length > 1) ...[
                                IconButton(
                                  tooltip: WidgetsLocalizations.of(context)
                                      .reorderItemUp,
                                  onPressed: busy || index == 0
                                      ? null
                                      : () => run('move', row, '$index'),
                                  icon: const Icon(
                                    CrabforgeSymbols.arrowUpward,
                                  ),
                                ),
                                IconButton(
                                  tooltip: WidgetsLocalizations.of(context)
                                      .reorderItemDown,
                                  onPressed: busy || index + 1 == rows.length
                                      ? null
                                      : () => run('move', row, '${index + 2}'),
                                  icon: const Icon(
                                    CrabforgeSymbols.arrowDownward,
                                  ),
                                ),
                              ],
                              for (final (action, title) in [
                                ('rename', s.keyRename),
                                if (!expired) ('rotate', s.rotateKey),
                                ('remove', s.remove),
                              ])
                                TextButton(
                                  onPressed: busy
                                      ? null
                                      : () => run(action, row),
                                  child: Text(title),
                                ),
                            ],
                          ),
                        ],
                      );
                    },
                  ),
                ),
            ],
          ),
        ),
        actions: [
          TextButton(
            onPressed: busy ? null : () => Navigator.pop(context),
            child: Text(material.closeButtonLabel),
          ),
          IconButton(
            tooltip: s.reload,
            onPressed: busy ? null : () => run('list'),
            icon: const Icon(CrabforgeSymbols.refresh),
          ),
          if (managingGroups)
            PopupMenuButton<BackupAction>(
              enabled: !busy,
              icon: const Icon(CrabforgeSymbols.sync),
              onSelected: transfer,
              itemBuilder: (_) => [
                if (!Platform.isAndroid && !Platform.isIOS) ...[
                  PopupMenuItem(
                    value: BackupAction.exportGroups,
                    child: Text(s.keyGroupExport),
                  ),
                  PopupMenuItem(
                    value: BackupAction.importGroups,
                    child: Text(s.keyGroupImport),
                  ),
                ],
                PopupMenuItem(
                  value: BackupAction.syncGroups,
                  child: Text(s.keyGroupSync),
                ),
              ],
            ),
          TextButton(
            onPressed: busy
                ? null
                : () => setState(() => managingGroups = !managingGroups),
            child: Text(managingGroups ? s.gatewayKeys : s.keyGroups),
          ),
          FilledButton.icon(
            onPressed: busy
                ? null
                : () => run(managingGroups ? 'group-add' : 'add'),
            icon: const Icon(CrabforgeSymbols.add),
            label: Text(managingGroups ? s.keyAddGroup : s.keyAdd),
          ),
        ],
      ),
    );
  }
}

class _Alias {
  _Alias(this.name, this.model);
  String name, model;
}

class _Aliases extends StatefulWidget {
  const _Aliases({
    required this.initial,
    required this.models,
    required this.save,
  });
  final Map<String, String> initial;
  final List<String> models;
  final Future<void> Function(Map<String, String>) save;

  @override
  State<_Aliases> createState() => _AliasesState();
}

class _AliasesState extends State<_Aliases> {
  late final rows = [
    for (final e in widget.initial.entries) _Alias(e.key, e.value),
  ];
  late final targets = widget.models.toSet();
  final scroll = ScrollController();
  bool saving = false;
  String? error;

  @override
  void dispose() {
    scroll.dispose();
    super.dispose();
  }

  Future<void> save() async {
    setState(() {
      saving = true;
      error = null;
    });
    try {
      await widget.save({for (final row in rows) row.name.trim(): row.model});
      if (mounted) Navigator.pop(context, true);
    } catch (e) {
      if (mounted) {
        setState(() {
          error = backendError(e);
          saving = false;
        });
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final s = context.strings;
    final seen = <String>{};
    final invalid = <_Alias>{};
    for (final row in rows) {
      final name = row.name.trim();
      final lower = name.toLowerCase();
      if (name.isEmpty ||
          utf8.encode(name).length > 120 ||
          RegExp(r'[\s*\x00-\x1f\x7f-\x9f]').hasMatch(name) ||
          lower.startsWith('re:') ||
          lower == row.model.toLowerCase() ||
          !seen.add(lower) ||
          !targets.contains(row.model)) {
        invalid.add(row);
      }
    }
    return PopScope(
      canPop: !saving,
      child: AlertDialog(
        title: Text(s.keyAliases),
        content: SizedBox(
          width: 520,
          height: 384,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Text(s.keyAliasesHelp),
              const SizedBox(height: 12),
              ModelPickerField(
                label: s.keyAliasAdd,
                models: widget.models,
                onSelected: saving || rows.length >= 200
                    ? null
                    : (model) {
                        setState(() => rows.insert(0, _Alias('', model)));
                        if (scroll.hasClients) scroll.jumpTo(0);
                      },
              ),
              const SizedBox(height: 8),
              Expanded(
                child: ListView.builder(
                  controller: scroll,
                  itemCount: rows.length,
                  findChildIndexCallback: (key) {
                    final index = rows.indexWhere((r) => ObjectKey(r) == key);
                    return index < 0 ? null : index;
                  },
                  itemBuilder: (_, index) {
                    final row = rows[index];
                    return Padding(
                      key: ObjectKey(row),
                      padding: const EdgeInsets.symmetric(vertical: 8),
                      child: Row(
                        children: [
                          Expanded(
                            child: Column(
                              children: [
                                TextFormField(
                                  key: ValueKey('gateway-alias-$index'),
                                  initialValue: row.name,
                                  enabled: !saving,
                                  autofocus: index == 0 && row.name.isEmpty,
                                  decoration: InputDecoration(
                                    labelText: s.keyAliasName,
                                    errorMaxLines: 3,
                                    errorText:
                                        invalid.contains(row) &&
                                            row.name.isNotEmpty
                                        ? s.keyAliasInvalid
                                        : null,
                                  ),
                                  onChanged: (value) =>
                                      setState(() => row.name = value),
                                ),
                                const SizedBox(height: 6),
                                ModelPickerField(
                                  label: s.models,
                                  models: widget.models,
                                  value: row.model,
                                  onSelected: saving
                                      ? null
                                      : (v) => setState(() => row.model = v),
                                ),
                              ],
                            ),
                          ),
                          IconButton(
                            tooltip: s.remove,
                            onPressed: saving
                                ? null
                                : () => setState(() => rows.remove(row)),
                            icon: const Icon(CrabforgeSymbols.delete),
                          ),
                        ],
                      ),
                    );
                  },
                ),
              ),
              if (error != null)
                Text(
                  error!,
                  maxLines: 3,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(color: Theme.of(context).colorScheme.error),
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
            onPressed: saving || invalid.isNotEmpty ? null : save,
            child: Text(s.save),
          ),
        ],
      ),
    );
  }
}

class _TrafficLimit extends StatefulWidget {
  const _TrafficLimit({
    required this.title,
    required this.help,
    required this.initial,
  });
  final String title;
  final String help;
  final int initial;

  @override
  State<_TrafficLimit> createState() => _TrafficLimitState();
}

class _TrafficLimitState extends State<_TrafficLimit> {
  late int? value = widget.initial;

  @override
  Widget build(BuildContext context) {
    final s = context.strings;
    final valid = value != null && value! >= 0 && value! <= 1000;
    return AlertDialog(
      scrollable: true,
      title: Text(widget.title),
      content: SizedBox(
        width: 380,
        child: TextFormField(
          key: const ValueKey('gateway-traffic-limit'),
          autofocus: true,
          initialValue: widget.initial == 0 ? '' : '${widget.initial}',
          keyboardType: TextInputType.number,
          decoration: InputDecoration(
            hintText: s.keyAll,
            helperText: widget.help,
            helperMaxLines: 6,
            errorText: valid ? null : '0–1000',
          ),
          onChanged: (text) => setState(
            () => value = text.isEmpty ? 0 : int.tryParse(text, radix: 10),
          ),
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: Text(s.cancel),
        ),
        FilledButton(
          onPressed: valid ? () => Navigator.pop(context, value) : null,
          child: Text(s.save),
        ),
      ],
    );
  }
}

class _KeyChoice extends StatelessWidget {
  const _KeyChoice({
    required this.label,
    this.help,
    required this.value,
    required this.choices,
    required this.onChanged,
  });

  final String label;
  final String? help;
  final String value;
  final Map<String, String> choices;
  final ValueChanged<String>? onChanged;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 8),
    child: InputDecorator(
      decoration: InputDecoration(
        labelText: label,
        helperText: help,
        helperMaxLines: 4,
        enabled: onChanged != null,
      ),
      child: DropdownButtonHideUnderline(
        child: DropdownButton<String>(
          icon: const Icon(CrabforgeSymbols.arrowDropDown),
          isExpanded: true,
          isDense: true,
          value: value,
          items: [
            for (final entry in choices.entries)
              DropdownMenuItem(
                value: entry.key,
                child: Text(entry.value, overflow: TextOverflow.ellipsis),
              ),
          ],
          onChanged: onChanged == null
              ? null
              : (v) {
                  if (v != null && v != value) onChanged!(v);
                },
        ),
      ),
    ),
  );
}

class _LimitDialog extends StatefulWidget {
  const _LimitDialog({
    required this.row,
    required this.models,
    required this.accounts,
  });
  final _KeyRow row;
  final Iterable<String> models, accounts;
  @override
  State<_LimitDialog> createState() => _LimitDialogState();
}

class _LimitDialogState extends State<_LimitDialog> {
  late final limits = (widget.row['limits'] as List).cast<_KeyRow>();
  final window = TextEditingController(),
      tokens = TextEditingController(),
      accountWindow = TextEditingController(),
      stopAt = TextEditingController(),
      cost = TextEditingController();
  String? account;
  int? index;
  final models = <String>{};
  bool cache = false;
  @override
  void initState() {
    super.initState();
    select(limits.firstOrNull);
  }

  @override
  void dispose() {
    window.dispose();
    accountWindow.dispose();
    stopAt.dispose();
    tokens.dispose();
    cost.dispose();
    super.dispose();
  }

  void select(_KeyRow? value) {
    index = value == null ? null : limits.indexOf(value) + 1;
    models
      ..clear()
      ..addAll(List<String>.from(value?['models'] ?? []));
    window.text = value?['window'] ?? 'day';
    account = value?['account'];
    accountWindow.text = value?['accountWindow'] ?? '';
    stopAt.text = value?['stopAt']?.toString() ?? '';
    tokens.text = value?['tokens']?.toString() ?? '';
    cost.text = value?['cost']?.toString() ?? '';
    cache = value?['countCache'] == true;
  }

  @override
  Widget build(BuildContext context) {
    final s = context.strings;
    final id = window.text.trim();
    final count = tokens.text.trim();
    final price = cost.text.trim();
    final usd = double.tryParse(price);
    final follows = id == 'account';
    final stop = follows ? double.tryParse(stopAt.text.trim()) : null;
    final interval = RegExp(r'^([1-9][0-9]{0,3})([hd])$').firstMatch(id);
    final periodValid =
        ['day', 'week', 'month', 'total'].contains(id) ||
        (interval != null &&
            int.parse(interval[1]!) <= (interval[2] == 'h' ? 8760 : 3650)) ||
        (follows &&
            account != null &&
            accountWindow.text.trim().isNotEmpty &&
            (stopAt.text.trim().isEmpty ||
                (stop != null && stop > 0 && stop <= 100)));
    final valid =
        periodValid &&
        (count.isNotEmpty || price.isNotEmpty || stop != null) &&
        (count.isEmpty ||
            (RegExp(r'^[0-9]+$').hasMatch(count) &&
                (int.tryParse(count) ?? 0) > 0)) &&
        (price.isEmpty || (usd != null && usd >= 1e-9 && usd <= 1e9));
    void update(String value) => setState(() {});
    return AlertDialog(
      scrollable: true,
      title: Text('${s.keyLimits} · ${widget.row['name']}'),
      content: SizedBox(
        width: 500,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            for (final limit in limits)
              ListTile(
                selected: index == limits.indexOf(limit) + 1,
                contentPadding: EdgeInsets.zero,
                title: Text(
                  '${limit['window']}   ${limit['usedTokens']} / ${limit['tokens'] ?? '∞'} tokens · USD ${limit['usedCost']} / ${limit['cost'] ?? '∞'}',
                ),
                subtitle: Text(
                  [
                    if ((limit['models'] as List).isNotEmpty)
                      (limit['models'] as List).join(', '),
                    if (limit['account'] != null)
                      '${limit['account']} · ${limit['accountWindow']}',
                    if ((limit['reservedTokens'] as num) > 0)
                      s.keyReserved(
                        '${limit['reservedTokens']} · USD ${limit['reservedCost']}',
                      ),
                    if (limit['resetsAt'] != null)
                      s.quotaReset(
                        DateTime.fromMillisecondsSinceEpoch(
                          (limit['resetsAt'] as int) * 1000,
                        ).toLocal().toString(),
                      ),
                  ].join('\n'),
                ),
                trailing: const Icon(CrabforgeSymbols.edit),
                onTap: () => setState(() => select(limit)),
              ),
            if (limits.isNotEmpty && limits.length < 5)
              Align(
                alignment: Alignment.centerLeft,
                child: TextButton(
                  onPressed: () => setState(() => select(null)),
                  child: Text(s.keyAddLimit),
                ),
              ),
            Text(s.keyPeriodHelp),
            const SizedBox(height: 8),
            Wrap(
              spacing: 6,
              runSpacing: 4,
              children: [
                for (final item in [
                  'day',
                  'week',
                  'month',
                  'total',
                  '5h',
                  'account',
                ])
                  ChoiceChip(
                    label: Text(item),
                    selected: id == item,
                    onSelected: (_) => setState(() => window.text = item),
                  ),
              ],
            ),
            TextField(
              controller: window,
              decoration: const InputDecoration(hintText: '5h / 10d'),
              onChanged: update,
            ),
            if (follows) ...[
              ModelPickerField(
                label: s.keyAccountWindow,
                value: account,
                models: widget.accounts,
                onSelected: (v) => setState(() => account = v),
              ),
              TextField(
                controller: accountWindow,
                decoration: InputDecoration(
                  labelText: s.keyAccountWindow,
                  hintText: 'weekly',
                ),
                onChanged: update,
              ),
              TextField(
                controller: stopAt,
                decoration: InputDecoration(labelText: '${s.accountCap} (%)'),
                onChanged: update,
              ),
            ],
            TextField(
              key: const ValueKey('gateway-limit-tokens'),
              controller: tokens,
              keyboardType: TextInputType.number,
              decoration: const InputDecoration(labelText: 'Tokens'),
              onChanged: update,
            ),
            TextField(
              controller: cost,
              keyboardType: const TextInputType.numberWithOptions(
                decimal: true,
              ),
              decoration: InputDecoration(
                labelText: '${s.estimatedCost} (USD)',
              ),
              onChanged: update,
            ),
            SwitchListTile(
              contentPadding: EdgeInsets.zero,
              title: Text(s.keyCountCache),
              value: cache,
              onChanged: (v) => setState(() => cache = v),
            ),
            ModelPickerField(
              label: s.models,
              models: widget.models,
              onSelected: (v) => setState(() => models.add(v)),
            ),
            if (models.isEmpty)
              Text(s.keyAll)
            else
              Wrap(
                spacing: 6,
                children: [
                  for (final model in models)
                    InputChip(
                      label: Text(model),
                      onDeleted: () => setState(() => models.remove(model)),
                    ),
                ],
              ),
          ],
        ),
      ),
      actions: [
        if (index != null)
          for (final (value, label) in [
            ('reset', s.keyResetLimit),
            ('remove', s.remove),
          ])
            TextButton(
              onPressed: () async {
                final yes = await showDialog<bool>(
                  context: context,
                  builder: (ctx) => AlertDialog(
                    title: Text(label),
                    content: Text(
                      '${widget.row['name']} · ${limits[index! - 1]['window']}',
                    ),
                    actions: [
                      TextButton(
                        onPressed: () => Navigator.pop(ctx),
                        child: Text(s.cancel),
                      ),
                      FilledButton(
                        onPressed: () => Navigator.pop(ctx, true),
                        child: Text(label),
                      ),
                    ],
                  ),
                );
                if (yes == true && context.mounted) {
                  Navigator.pop(context, <String, dynamic>{
                    'period': value,
                    'index': index,
                  });
                }
              },
              child: Text(label),
            ),
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: Text(s.cancel),
        ),
        FilledButton(
          onPressed: valid
              ? () => Navigator.pop(context, <String, dynamic>{
                  'period': id,
                  'index': index,
                  'models': models.toList(),
                  if (follows) ...{
                    'account': account,
                    'window': accountWindow.text.trim(),
                    'stopAt': stop,
                  },
                  'tokens': count.isEmpty ? null : count,
                  'cost': usd,
                  'cache': cache,
                })
              : null,
          child: Text(s.save),
        ),
      ],
    );
  }
}

class _Editor extends StatefulWidget {
  const _Editor({
    required this.action,
    required this.row,
    required this.models,
    required this.accounts,
    required this.servers,
    required this.issuers,
  });
  final String action;
  final _KeyRow? row;
  final List<String> models, accounts, servers;
  final List<_KeyRow> issuers;
  @override
  State<_Editor> createState() => _EditorState();
}

class _EditorState extends State<_Editor> {
  bool exclude = false;
  bool temporary = false, readOnly = false;
  String minutes = '60', issuer = '', tokens = '', cost = '';
  String credential = '';
  late String name = widget.row?['name'] ?? '';
  late final models = Set<String>.from(widget.row?['models'] ?? []);
  late final accounts = Set<String>.from(widget.row?['accounts'] ?? []);
  late final mcp = Set<String>.from(widget.row?['mcp'] ?? []);
  final tool = TextEditingController();

  @override
  void dispose() {
    tool.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final s = context.strings;
    final action = widget.action;
    final isGroup = action.startsWith('group-');
    final lifetime = int.tryParse(minutes);
    final usd = double.tryParse(cost);
    final validIssue =
        !temporary ||
        (lifetime != null &&
            lifetime >= 1 &&
            lifetime <= 43200 &&
            (readOnly ||
                ((tokens.isEmpty || (int.tryParse(tokens) ?? 0) > 0) &&
                    (cost.isEmpty ||
                        (usd != null && usd >= 1e-9 && usd <= 1e9)))));
    final validSecret =
        credential.isEmpty ||
        (RegExp(r'^[!-~]{8,256}$').hasMatch(credential) &&
            !credential.startsWith('sk-forge-'));
    return AlertDialog(
      scrollable: true,
      title: Text(
        action == 'add'
            ? s.keyAdd
            : action == 'group-add'
            ? s.keyAddGroup
            : widget.row!['name'],
      ),
      content: SizedBox(
        width: 480,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          mainAxisSize: MainAxisSize.min,
          children: [
            if (action == 'add' || action == 'rename' || action == 'group-add')
              TextFormField(
                key: const ValueKey('gateway-client-name'),
                autofocus: true,
                initialValue: name,
                decoration: InputDecoration(labelText: s.agentResourceName),
                onChanged: (value) => setState(() => name = value),
              ),
            if (action == 'rotate') Text(s.rotateKeyHelp),
            if (action == 'add') ...[
              SwitchListTile(
                contentPadding: EdgeInsets.zero,
                title: Text(s.keyReadOnly),
                value: readOnly,
                onChanged: (v) => setState(() => readOnly = v),
              ),
              SwitchListTile(
                contentPadding: EdgeInsets.zero,
                title: Text(s.keyTemporary),
                value: temporary,
                onChanged: credential.isEmpty
                    ? (v) => setState(() => temporary = v)
                    : null,
              ),
              if (temporary) ...[
                TextFormField(
                  key: const ValueKey('gateway-key-lifetime'),
                  initialValue: minutes,
                  inputFormatters: [FilteringTextInputFormatter.digitsOnly],
                  keyboardType: TextInputType.number,
                  decoration: InputDecoration(
                    labelText: s.keyMinutes,
                    hintText: '1–43200',
                  ),
                  onChanged: (v) => setState(() => minutes = v),
                ),
                if (widget.issuers.isNotEmpty)
                  DropdownButtonFormField<String>(
                    icon: const Icon(CrabforgeSymbols.arrowDropDown),
                    initialValue: issuer,
                    isExpanded: true,
                    decoration: InputDecoration(
                      labelText: s.keyParent,
                      helperText: s.keyIssuerHelp,
                      helperMaxLines: 4,
                    ),
                    items: [
                      DropdownMenuItem(value: '', child: Text(s.disabled)),
                      for (final row in widget.issuers)
                        DropdownMenuItem(
                          value: row['id'],
                          child: Text(
                            '${row['name']} · ••••${row['suffix']}',
                            overflow: TextOverflow.ellipsis,
                          ),
                        ),
                    ],
                    onChanged: (v) => setState(() => issuer = v ?? ''),
                  ),
                if (!readOnly) ...[
                  const SizedBox(height: 12),
                  Text(
                    s.keyLimits,
                    style: Theme.of(context).textTheme.titleSmall,
                  ),
                  const SizedBox(height: 12),
                  TextFormField(
                    key: const ValueKey('gateway-issue-tokens'),
                    initialValue: tokens,
                    keyboardType: TextInputType.number,
                    inputFormatters: [FilteringTextInputFormatter.digitsOnly],
                    decoration: const InputDecoration(
                      labelText: 'Tokens',
                      hintText: '∞',
                    ),
                    onChanged: (v) => setState(() => tokens = v),
                  ),
                  const SizedBox(height: 12),
                  TextFormField(
                    key: const ValueKey('gateway-issue-cost'),
                    initialValue: cost,
                    keyboardType: const TextInputType.numberWithOptions(
                      decimal: true,
                    ),
                    decoration: InputDecoration(
                      labelText: '${s.estimatedCost} (USD)',
                      hintText: '∞',
                    ),
                    onChanged: (v) => setState(() => cost = v.trim()),
                  ),
                ],
              ],
            ],
            if ((action == 'add' && !temporary) || action == 'rotate')
              TextField(
                key: const ValueKey('gateway-custom-credential'),
                obscureText: true,
                enableSuggestions: false,
                autocorrect: false,
                decoration: InputDecoration(
                  labelText: s.keyCustom,
                  helperText: s.keyCustomHelp,
                  helperMaxLines: 3,
                ),
                onChanged: (v) => setState(() => credential = v),
              ),
            if (['add', 'models', 'accounts'].contains(action))
              Padding(
                padding: const EdgeInsets.symmetric(vertical: 12),
                child: Text(
                  temporary && issuer.isNotEmpty
                      ? s.keyIssuerHelp
                      : s.keyScopeHelp,
                ),
              ),
            for (final (field, title, choices, selected) in [
              ('models', s.models, widget.models, models),
              ('accounts', s.keyAccounts, widget.accounts, accounts),
              ('mcp', s.mcpLibrary, widget.servers, mcp),
            ])
              if (action == 'add' ||
                  action == field ||
                  (isGroup && field == 'accounts')) ...[
                if (field == 'accounts' && !isGroup)
                  SwitchListTile(
                    contentPadding: EdgeInsets.zero,
                    title: Text(s.keyExclude),
                    value: exclude,
                    onChanged: (v) => setState(() => exclude = v),
                  ),
                if (field == 'models' || field == 'mcp')
                  CheckboxListTile(
                    contentPadding: EdgeInsets.zero,
                    title: Text(field == 'models' ? s.keyNoModels : s.keyNoMcp),
                    value: selected.contains('none'),
                    onChanged: (v) => setState(() {
                      selected.clear();
                      if (v == true) selected.add('none');
                    }),
                  ),
                ModelPickerField(
                  label: title,
                  models: choices,
                  onSelected: (value) => setState(() {
                    selected.remove('none');
                    if (field == 'accounts' && !isGroup) {
                      final denied = value.startsWith('@')
                          ? '!$value'
                          : value.replaceFirst('/', '/!');
                      selected.remove(exclude ? value : denied);
                      selected.add(exclude ? denied : value);
                      exclude = false;
                    } else {
                      if (field == 'mcp') {
                        selected.removeWhere((s) => s.startsWith('$value/'));
                      }
                      selected.add(value);
                    }
                  }),
                ),
                if (field == 'mcp' && choices.isNotEmpty)
                  TextField(
                    controller: tool,
                    decoration: const InputDecoration(hintText: 'server/tool'),
                    onChanged: (_) => setState(() {}),
                    onSubmitted: (value) {
                      if (!validTool(value)) return;
                      setState(() {
                        selected.remove('none');
                        selected.remove(value.split('/').first);
                        selected.add(value);
                        tool.clear();
                      });
                    },
                  ),
                Padding(
                  padding: const EdgeInsets.only(top: 6, bottom: 12),
                  child: isGroup && selected.isEmpty
                      ? const SizedBox.shrink()
                      : selected.isEmpty
                      ? Text(
                          temporary && issuer.isNotEmpty
                              ? s.keyParent
                              : s.keyAll,
                        )
                      : Wrap(
                          spacing: 6,
                          runSpacing: 4,
                          children: [
                            for (final item in selected)
                              InputChip(
                                label: Text(item),
                                onDeleted: () =>
                                    setState(() => selected.remove(item)),
                              ),
                          ],
                        ),
                ),
              ],
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: Text(s.cancel),
        ),
        FilledButton(
          onPressed:
              name.trim().isEmpty ||
                  !validSecret ||
                  !validIssue ||
                  (tool.text.isNotEmpty && !validTool(tool.text)) ||
                  (isGroup && accounts.isEmpty)
              ? null
              : () => Navigator.pop(context, <String, dynamic>{
                  'name': name.trim(),
                  if (action == 'add') 'readOnly': readOnly,
                  if (temporary) ...{
                    'ttl': '${lifetime}m',
                    if (issuer.isNotEmpty) 'issuer': issuer,
                    if (!readOnly && tokens.isNotEmpty) 'tokens': tokens,
                    if (!readOnly && cost.isNotEmpty) 'cost': usd,
                  },
                  if (credential.isNotEmpty) 'credential': credential,
                  'models': action == 'models' && models.isEmpty
                      ? ['all']
                      : models.toList(),
                  'accounts': action == 'accounts' && accounts.isEmpty
                      ? ['all']
                      : accounts.toList(),
                  if (action == 'add' || action == 'mcp')
                    'mcp': tool.text.isNotEmpty
                        ? {
                            ...mcp.where(
                              (v) =>
                                  v != 'none' &&
                                  v != tool.text.split('/').first,
                            ),
                            tool.text,
                          }.toList()
                        : action == 'mcp' && mcp.isEmpty
                        ? ['all']
                        : mcp.toList(),
                }),
          child: Text(action == 'rotate' ? s.rotateKey : s.save),
        ),
      ],
    );
  }

  bool validTool(String text) {
    final parts = text.split('/');
    return parts.length == 2 &&
        widget.servers.contains(parts.first) &&
        RegExp(r'^[a-zA-Z0-9_.-]{1,128}$').hasMatch(parts.last);
  }
}
