import 'dart:async';

import 'package:flutter/material.dart';

import 'appearance.dart';
import 'backend_error.dart';
import 'language.dart';
import 'library_query.dart';
import 'material_symbols.dart';
import 'src/rust/api.dart' as api;

enum BackupAction {
  memories,
  syncGroups,
  syncProfiles,
  syncAgents,
  syncAgentFiles,
  syncMcp,
  syncProviders,
  syncCommands,
  syncSubagents,
  syncRuleDefinitions,
  syncSkills,
  syncPlugins,
  syncHooks,
  syncEnvironment,
  syncInstructions,
  syncUsage,
  syncSettings,
  exportGroups,
  importGroups,
}

enum _Storage {
  webDav('WebDAV'),
  s3('S3'),
  azure('Azure Blob'),
  github('GitHub');

  const _Storage(this.label);
  final String label;
}

class BackupDialog extends StatefulWidget {
  const BackupDialog({super.key, required this.action, this.path});
  final BackupAction action;
  final String? path;

  @override
  State<BackupDialog> createState() => _BackupDialogState();
}

class _BackupDialogState extends State<BackupDialog> {
  final url = TextEditingController();
  final user = TextEditingController();
  final password = TextEditingController();
  final passphrase = TextEditingController();
  final endpoint = TextEditingController();
  final region = TextEditingController();
  final branch = TextEditingController();
  _Storage storage = _Storage.webDav;
  bool pathStyle = false;
  Map<String, dynamic>? report;
  Map<String, dynamic>? schedule;
  Timer? cooldown;
  int? every;
  bool loadingSchedule = false;
  String? scheduleError;
  String? error;
  bool busy = false;
  bool applied = false;
  bool get remote => section.isNotEmpty;

  String get section => switch (widget.action) {
    BackupAction.memories => 'memory',
    BackupAction.syncGroups => 'groups',
    BackupAction.syncProfiles => 'profiles',
    BackupAction.syncAgents => 'agents',
    BackupAction.syncAgentFiles => 'agent-files',
    BackupAction.syncMcp => 'mcp',
    BackupAction.syncProviders => 'providers',
    BackupAction.syncCommands => 'commands',
    BackupAction.syncSubagents => 'subagents',
    BackupAction.syncRuleDefinitions => 'rules',
    BackupAction.syncSkills => 'skills',
    BackupAction.syncPlugins => 'plugins',
    BackupAction.syncHooks => 'hooks',
    BackupAction.syncEnvironment => 'environment',
    BackupAction.syncInstructions => 'instructions',
    BackupAction.syncUsage => 'usage',
    BackupAction.syncSettings => 'settings',
    BackupAction.exportGroups || BackupAction.importGroups => '',
  };

  @override
  void initState() {
    super.initState();
    if (remote) manage('status');
  }

  void updateSchedule(Map<String, dynamic>? value) {
    cooldown?.cancel();
    final saved = value?['configured'] == true ? value : null;
    if (schedule?['revision'] != saved?['revision']) {
      if (report?['applied'] == false) report = null;
      every = null;
    }
    schedule = saved;
    if (saved?['limited_until'] case final int seconds) {
      final remaining = DateTime.fromMillisecondsSinceEpoch(seconds * 1000)
          .difference(DateTime.now());
      if (remaining > Duration.zero) {
        cooldown = Timer(remaining + const Duration(milliseconds: 1), () {
          if (mounted) setState(() => updateSchedule(schedule));
        });
      }
    }
  }

  Future<void> manage(String action) async {
    if (busy || loadingSchedule) return;
    setState(() {
      loadingSchedule = true;
      scheduleError = null;
      if (action == 'now') {
        report = null;
        error = null;
      }
    });
    try {
      final result = await decodeLibraryResult(
        await api.backupSchedule(
          section: section,
          action: action,
          revision: action == 'status'
              ? null
              : schedule?['revision'] as String?,
        ),
      );
      if (!mounted) return;
      setState(() {
        updateSchedule(result);
        if (action == 'now') {
          applied = true;
          report = result.remove('report') as Map<String, dynamic>?;
        }
      });
    } catch (e) {
      if (!mounted) return;
      if (action != 'status') {
        // A failed attempt can set a new server cooldown or invalidate the
        // displayed revision. Read it back before accepting another action.
        try {
          final fresh = await decodeLibraryResult(
            await api.backupSchedule(section: section, action: 'status'),
          );
          if (!mounted) return;
          updateSchedule(fresh);
        } catch (_) {
          if (mounted) updateSchedule(null);
        }
      }
      if (mounted) setState(() => scheduleError = backendError(e));
    } finally {
      if (mounted) setState(() => loadingSchedule = false);
    }
  }

  @override
  void dispose() {
    cooldown?.cancel();
    url.dispose();
    user.dispose();
    password.dispose();
    passphrase.dispose();
    endpoint.dispose();
    region.dispose();
    branch.dispose();
    super.dispose();
  }

  void edit(String _) => setState(() {
    report = null;
    error = null;
  });

  void changeStore(_Storage? value) {
    if (value == null || value == storage) return;
    storage = value;
    every = null;
    url.clear();
    user.clear();
    password.clear();
    endpoint.clear();
    edit('');
  }

  void fillAzureDestination(String value) {
    if (url.text.isNotEmpty || endpoint.text.isNotEmpty) return;
    final sas = Uri.tryParse(value.trim());
    if (sas == null ||
        !sas.hasQuery ||
        sas.host.isEmpty ||
        sas.userInfo.isNotEmpty ||
        sas.hasFragment ||
        !const ['http', 'https'].contains(sas.scheme)) {
      return;
    }
    final parts = sas.pathSegments.where((s) => s.isNotEmpty).toList();
    final emulator =
        parts.length == 2 && (sas.host.startsWith('127.') || sas.host == '::1');
    if (!emulator && (parts.length != 1 || !sas.host.contains('.blob.'))) {
      return;
    }
    final account = emulator ? parts.first : sas.host.split('.').first;
    if (!RegExp(r'^[a-z0-9]{3,24}$').hasMatch(account) ||
        !RegExp(r'^[a-z0-9-]{3,63}$').hasMatch(parts.last)) {
      return;
    }
    url.text = 'azure://$account/${parts.last}';
    final base = emulator ? '${sas.origin}/$account' : sas.origin;
    if (base != 'https://$account.blob.core.windows.net') {
      endpoint.text = base;
    }
  }

  String? get destination {
    final uri = Uri.tryParse(url.text.trim());
    if (uri == null ||
        uri.host.isEmpty ||
        uri.userInfo.isNotEmpty ||
        uri.hasQuery ||
        uri.hasFragment) {
      return null;
    }
    final options = <String, String>{};
    switch (storage) {
      case _Storage.webDav:
        if (uri.scheme != 'https' && uri.scheme != 'http') return null;
      case _Storage.s3:
        if (uri.scheme != 's3' ||
            user.text.trim().isEmpty ||
            password.text.isEmpty) {
          return null;
        }
        if (endpoint.text.trim().isNotEmpty) {
          options['endpoint'] = endpoint.text.trim();
        }
        if (region.text.trim().isNotEmpty) {
          options['region'] = region.text.trim();
        }
        if (pathStyle) options['path-style'] = 'yes';
      case _Storage.github:
        if (uri.scheme != 'github' ||
            uri.pathSegments.isEmpty ||
            uri.pathSegments.first.isEmpty ||
            password.text.isEmpty) {
          return null;
        }
        if (branch.text.trim().isNotEmpty) {
          options['branch'] = branch.text.trim();
        }
      case _Storage.azure:
        if (uri.scheme != 'azure' ||
            uri.pathSegments.isEmpty ||
            uri.pathSegments.first.isEmpty ||
            password.text.isEmpty) {
          return null;
        }
        if (endpoint.text.trim().isNotEmpty) {
          options['endpoint'] = endpoint.text.trim();
        }
    }
    return options.isEmpty
        ? uri.toString()
        : uri.replace(queryParameters: options).toString();
  }

  Future<void> sync({String? revision}) async {
    final location = remote ? destination : widget.path;
    if (location == null) return;
    setState(() {
      busy = true;
      error = null;
      report = null;
    });
    try {
      final result = await decodeLibraryResult(
        remote
            ? await api.synchronizeBackup(
                section: section,
                url: location,
                user: user.text,
                password: password.text,
                passphrase: passphrase.text,
                revision: revision,
                every: revision == null ? null : every,
              )
            : await api.transferAccountGroups(
                operation: widget.action == BackupAction.importGroups
                    ? 'import'
                    : 'export',
                location: location,
                passphrase: passphrase.text,
                revision: revision,
              ),
      );
      if (!mounted) return;
      if (!remote &&
          (result['applied'] == true || result['exported'] != null)) {
        Navigator.pop(context, true);
        return;
      }
      setState(() {
        report = result;
        if (result['schedule'] case final Map<String, dynamic> saved) {
          updateSchedule(saved);
          scheduleError = null;
        }
        applied |= result['applied'] == true;
      });
    } catch (e) {
      if (mounted) setState(() => error = backendError(e));
    } finally {
      if (mounted) setState(() => busy = false);
    }
  }

  Widget field(
    TextEditingController controller,
    String label, {
    bool secret = false,
    TextInputType? keyboard,
    String? hint,
  }) => TextField(
    key: ObjectKey(controller),
    controller: controller,
    enabled: !busy,
    onChanged: (value) {
      if (controller == url || controller == endpoint || controller == user) {
        password.clear();
        every = null;
      } else if (controller == password && storage == _Storage.azure) {
        fillAzureDestination(value);
      }
      edit(value);
    },
    obscureText: secret,
    enableSuggestions: !secret,
    autocorrect: false,
    keyboardType: keyboard,
    decoration: InputDecoration(labelText: label, hintText: hint),
  );

  Widget frequency(int value, {required bool saved}) {
    final strings = context.strings;
    final local = MaterialLocalizations.of(context);
    return DropdownButtonFormField<int>(
      key: ValueKey('sync-interval-$saved-$value'),
      initialValue: value,
      isExpanded: true,
      decoration: InputDecoration(labelText: strings.syncInterval),
      icon: const Icon(CrabforgeSymbols.arrowDropDown),
      items: [
        DropdownMenuItem(value: 0, child: Text(strings.syncManual)),
        for (final minutes in const [3, 15, 30, 60])
          DropdownMenuItem(
            value: minutes,
            child: Text(
              strings.quotaDuration('minutes', local.formatDecimal(minutes)),
            ),
          ),
      ],
      onChanged: busy || loadingSchedule
          ? null
          : (minutes) {
              if (minutes == null || minutes == value) return;
              if (saved) {
                manage(minutes == 0 ? 'manual' : '$minutes');
              } else {
                setState(() => every = minutes);
              }
            },
    );
  }

  Widget savedSchedule(Map<String, dynamic> saved) {
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    final strings = context.strings;
    final local = MaterialLocalizations.of(context);
    final unavailable = saved['unavailable'] == true;
    final until = saved['limited_until'] as int? ?? 0;
    final waiting = until * 1000 > DateTime.now().millisecondsSinceEpoch;
    String stamp(int seconds) {
      final date = DateTime.fromMillisecondsSinceEpoch(seconds * 1000);
      return '${local.formatMediumDate(date)} · ${local.formatTimeOfDay(TimeOfDay.fromDateTime(date))}';
    }

    return Card.filled(
      margin: const EdgeInsets.only(bottom: MaterialSpacing.large),
      color: colors.surfaceContainerHigh,
      child: Padding(
        padding: const EdgeInsets.all(MaterialSpacing.large),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          spacing: MaterialSpacing.small,
          children: [
            Row(
              children: [
                Icon(CrabforgeSymbols.update, color: colors.primary),
                const SizedBox(width: MaterialSpacing.small),
                Expanded(
                  child: Text(
                    strings.syncSaved,
                    style: theme.textTheme.titleMedium,
                  ),
                ),
                IconButton(
                  key: const ValueKey('sync-refresh'),
                  onPressed: busy || loadingSchedule
                      ? null
                      : () => manage('status'),
                  tooltip: local.refreshIndicatorSemanticLabel,
                  icon: const Icon(CrabforgeSymbols.sync),
                ),
              ],
            ),
            if (unavailable)
              Text(
                strings.syncUnavailable,
                style: theme.textTheme.bodyMedium?.copyWith(
                  color: colors.error,
                ),
              )
            else ...[
              SelectableText(
                saved['destination'] as String,
                style: theme.textTheme.bodyMedium,
              ),
              frequency(saved['minutes'] as int, saved: true),
              if (saved['failed'] == true)
                Text(
                  strings.syncFailed,
                  style: theme.textTheme.bodyMedium?.copyWith(
                    color: colors.error,
                  ),
                ),
              Text(
                '${strings.syncLast} · ${stamp(saved['succeeded'] as int)}',
                style: theme.textTheme.bodySmall,
              ),
              if (waiting)
                Text(
                  '${strings.syncRetryAfter} · ${stamp(until)}',
                  style: theme.textTheme.bodySmall,
                )
              else if (saved['next'] case final int next)
                Text(
                  '${strings.syncNext} · ${stamp(next)}',
                  style: theme.textTheme.bodySmall,
                ),
            ],
            Wrap(
              spacing: MaterialSpacing.small,
              runSpacing: MaterialSpacing.compact,
              children: [
                if (!unavailable)
                  FilledButton.tonalIcon(
                    key: const ValueKey('sync-now'),
                    icon: const Icon(CrabforgeSymbols.sync),
                    onPressed: busy || loadingSchedule || waiting
                        ? null
                        : () => manage('now'),
                    label: Text(strings.syncNow),
                  ),
                TextButton(
                  key: const ValueKey('sync-off'),
                  onPressed: busy || loadingSchedule
                      ? null
                      : () => manage('off'),
                  child: Text(strings.syncForget),
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }

  String changeName(String name) {
    if (widget.action == BackupAction.syncAgentFiles) {
      final parts = name.split('.');
      final owner = switch (parts.first) {
        'claude' => 'Claude Code',
        'codex' => 'Codex',
        'pi' => 'Pi',
        _ => parts.first,
      };
      return [owner, if (parts.length > 1) parts.skip(1).join('.')].join(' · ');
    }
    if (widget.action == BackupAction.syncAgents) {
      return switch (name) {
        'agy' => 'Antigravity CLI',
        'agy.subagent' => 'Antigravity CLI · ${context.strings.agySubagent}',
        'gemini' => 'Gemini CLI',
        'antigravity' => 'Antigravity',
        'claude' => 'Claude Code',
        'codex' => 'Codex',
        'opencode' => 'OpenCode',
        'grok' => 'Grok Build',
        'qwen' => 'Qwen Code',
        _ => name,
      };
    }
    if (widget.action != BackupAction.syncSettings) return name;
    final strings = context.strings;
    return switch (name) {
      'groupFirstToken' => strings.firstContentSeconds,
      'groupPatience' => strings.groupPatienceSeconds,
      'classifyTimeout' => strings.classifyTimeoutSeconds,
      'vision' => strings.mcpVision,
      'imageGen' => strings.mcpImageModel,
      'videoGen' => strings.mcpVideoModel,
      'searcher' => strings.mcpWebSearch,
      'searcherThen' => strings.searchFallbacks,
      'searchApiPlan' => strings.searchApiPlan,
      'searchFirst' => strings.searchApiFirst,
      'searchCount' => strings.mcpSearchCount,
      _ => name,
    };
  }

  Widget changes(String label, List items) {
    if (items.isEmpty) {
      return Text('$label · ${context.strings.keyGroupUnchanged}');
    }
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(label, style: Theme.of(context).textTheme.titleSmall),
        SizedBox(
          height: 144,
          child: ListView.builder(
            primary: false,
            itemCount: items.length,
            itemBuilder: (_, index) {
              final change = items[index] as Map;
              Set<String> values(String side) => {
                for (final id in List<String>.from(change[side] ?? const []))
                  if (id.isEmpty && change['name'] == 'agy.subagent')
                    context.strings.agyRequestedModel
                  else
                    id,
              };
              final before = values('before');
              final after = values('after');
              final lines = [
                for (final id in before)
                  if (!after.contains(id)) '− $id',
                for (final id in after)
                  if (!before.contains(id)) '+ $id',
              ];
              return ListTile(
                contentPadding: EdgeInsets.zero,
                title: Text(changeName(change['name'])),
                leading: widget.action == BackupAction.syncEnvironment
                    ? Icon(
                        after.isEmpty
                            ? CrabforgeSymbols.delete
                            : CrabforgeSymbols.add,
                      )
                    : null,
                subtitle: widget.action == BackupAction.syncEnvironment
                    ? null
                    : SelectableText(lines.join('\n')),
              );
            },
          ),
        ),
      ],
    );
  }

  @override
  Widget build(BuildContext context) {
    final strings = context.strings;
    final local = MaterialLocalizations.of(context);
    final result = report;
    final revision = result?['revision'] as String?;
    final exporting = widget.action == BackupAction.exportGroups;
    final ready =
        !busy &&
        !loadingSchedule &&
        passphrase.text.isNotEmpty &&
        (!remote || destination != null);
    final title = switch (widget.action) {
      BackupAction.memories => strings.memorySync,
      BackupAction.syncProfiles => strings.syncProfiles,
      BackupAction.syncAgents => strings.syncAgents,
      BackupAction.syncAgentFiles => strings.syncAgentFiles,
      BackupAction.syncMcp => strings.syncMcpDefinitions,
      BackupAction.syncProviders => strings.syncProviders,
      BackupAction.syncCommands => strings.syncCommands,
      BackupAction.syncSubagents => strings.syncSubagents,
      BackupAction.syncRuleDefinitions => strings.syncRuleDefinitions,
      BackupAction.syncSkills => strings.syncSkills,
      BackupAction.syncPlugins => strings.syncPlugins,
      BackupAction.syncHooks => strings.syncHooks,
      BackupAction.syncEnvironment => strings.syncEnvironment,
      BackupAction.syncInstructions => strings.syncInstructions,
      BackupAction.syncUsage => strings.syncUsage,
      BackupAction.syncSettings => strings.syncSettings,
      BackupAction.syncGroups => strings.keyGroupSync,
      BackupAction.importGroups => strings.keyGroupImport,
      BackupAction.exportGroups => strings.keyGroupExport,
    };
    final help = switch (widget.action) {
      BackupAction.syncMcp => strings.syncMcpDefinitionsHelp,
      BackupAction.syncProviders => strings.syncProvidersHelp,
      BackupAction.syncCommands ||
      BackupAction.syncSubagents => strings.syncResourcesHelp,
      BackupAction.syncRuleDefinitions => strings.syncRuleDefinitionsHelp,
      BackupAction.syncSkills => strings.syncSkillsHelp,
      BackupAction.syncPlugins => strings.syncPluginsHelp,
      BackupAction.syncHooks => strings.syncHooksHelp,
      BackupAction.syncEnvironment => strings.syncEnvironmentHelp,
      BackupAction.syncInstructions => strings.syncInstructionsHelp,
      BackupAction.syncUsage => strings.syncUsageHelp,
      BackupAction.syncAgents => strings.syncAgentsHelp,
      BackupAction.syncAgentFiles => strings.syncAgentFilesHelp,
      BackupAction.syncSettings => strings.syncSettingsHelp,
      _ => null,
    };
    return PopScope(
      canPop: !busy && !loadingSchedule,
      child: AlertDialog(
        title: Text(title),
        scrollable: true,
        content: SizedBox(
          width: 480,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              if (help != null) ...[
                Text(help, style: Theme.of(context).textTheme.bodyMedium),
                const SizedBox(height: MaterialSpacing.large),
              ],
              if (remote) ...[
                if (loadingSchedule) const LinearProgressIndicator(),
                if (schedule case final saved?) savedSchedule(saved),
                if (scheduleError case final message?)
                  SelectableText(
                    message,
                    style: TextStyle(
                      color: Theme.of(context).colorScheme.error,
                    ),
                  ),
                DropdownButtonFormField<_Storage>(
                  key: const ValueKey('backup-storage'),
                  initialValue: storage,
                  icon: const Icon(CrabforgeSymbols.arrowDropDown),
                  items: [
                    for (final value in _Storage.values)
                      if (widget.action != BackupAction.syncUsage ||
                          value == _Storage.webDav ||
                          value == _Storage.s3)
                        DropdownMenuItem(
                          value: value,
                          child: Text(value.label),
                        ),
                  ],
                  onChanged: busy ? null : changeStore,
                ),
                const SizedBox(height: MaterialSpacing.medium),
                if (storage == _Storage.webDav) ...[
                  field(
                    url,
                    strings.memorySyncUrl,
                    keyboard: TextInputType.url,
                  ),
                  field(user, strings.memorySyncUser),
                  field(password, strings.memorySyncPassword, secret: true),
                ] else if (storage == _Storage.s3) ...[
                  field(
                    url,
                    strings.backupBucket,
                    keyboard: TextInputType.url,
                    hint: 's3://bucket/folder',
                  ),
                  field(
                    endpoint,
                    strings.backupEndpoint,
                    keyboard: TextInputType.url,
                    hint: 'https://…',
                  ),
                  field(region, strings.backupRegion, hint: 'us-east-1 / auto'),
                  SwitchListTile.adaptive(
                    contentPadding: EdgeInsets.zero,
                    title: Text(strings.backupPathStyle),
                    value: pathStyle,
                    onChanged: busy
                        ? null
                        : (value) {
                            pathStyle = value;
                            edit('');
                          },
                  ),
                  field(user, strings.backupAccessKey),
                  field(password, strings.backupSecretKey, secret: true),
                ] else if (storage == _Storage.azure) ...[
                  field(
                    url,
                    strings.backupAzureContainer,
                    keyboard: TextInputType.url,
                    hint: 'azure://account/container/folder',
                  ),
                  field(
                    endpoint,
                    strings.backupAzureEndpoint,
                    keyboard: TextInputType.url,
                    hint: 'https://account.blob.core.windows.net',
                  ),
                  field(password, strings.backupAzureCredential, secret: true),
                ] else ...[
                  field(
                    url,
                    strings.backupRepository,
                    keyboard: TextInputType.url,
                    hint: 'github://owner/repo/folder',
                  ),
                  field(branch, strings.backupBranch),
                  field(password, strings.backupToken, secret: true),
                ],
              ] else
                SelectableText(widget.path!),
              field(passphrase, strings.memorySyncPassphrase, secret: true),
              if (remote && schedule?['unavailable'] != true) ...[
                SwitchListTile(
                  key: const ValueKey('sync-save'),
                  contentPadding: EdgeInsets.zero,
                  title: Text(
                    schedule == null ? strings.syncSave : strings.syncReplace,
                  ),
                  subtitle: Text(strings.syncSaveHelp),
                  value: every != null,
                  onChanged: busy || loadingSchedule
                      ? null
                      : (on) => setState(
                          () => every = on
                              ? (widget.action == BackupAction.syncUsage
                                    ? 15
                                    : 3)
                              : null,
                        ),
                ),
                if (every case final minutes?) frequency(minutes, saved: false),
              ],
              const SizedBox(height: MaterialSpacing.medium),
              if (busy) const LinearProgressIndicator(),
              if (result != null && widget.action == BackupAction.memories)
                Text(
                  strings.memorySyncChanges(
                    local.formatDecimal(result['downloaded'] as int),
                    local.formatDecimal(result['updated'] as int),
                    local.formatDecimal(result['removed'] as int),
                    local.formatDecimal(result['uploaded'] as int),
                  ),
                ),
              if (result?['localChanges'] case final List localChanges)
                changes(strings.keyGroupLocal, localChanges),
              if (result?['remoteChanges'] case final List remoteChanges)
                changes(strings.keyGroupRemote, remoteChanges),
              if (result?['skillGroups'] case final Map groups) ...[
                const SizedBox(height: MaterialSpacing.medium),
                Text(
                  strings.skillGroups,
                  style: Theme.of(context).textTheme.titleMedium,
                ),
                if (groups['skipped'] == true) Text(strings.skillGroupsSkipped),
                if (groups['localChanges'] case final List edits
                    when edits.isNotEmpty)
                  changes(strings.keyGroupLocal, edits),
                if (groups['remoteChanges'] case final List edits
                    when edits.isNotEmpty)
                  changes(strings.keyGroupRemote, edits),
              ],
              if (result?['skipped'] case final List skipped
                  when skipped.isNotEmpty) ...[
                const SizedBox(height: MaterialSpacing.small),
                Text(switch (widget.action) {
                  BackupAction.syncMcp => strings.syncMcpDefinitionsSkipped,
                  BackupAction.syncProviders => strings.syncProvidersSkipped,
                  BackupAction.syncAgentFiles => strings.syncAgentFilesSkipped,
                  BackupAction.syncCommands ||
                  BackupAction.syncRuleDefinitions ||
                  BackupAction.syncSkills ||
                  BackupAction.syncPlugins ||
                  BackupAction.syncHooks ||
                  BackupAction.syncEnvironment ||
                  BackupAction.syncInstructions ||
                  BackupAction.syncSubagents => strings.syncResourcesSkipped,
                  _ => strings.syncAgentsSkipped,
                }, style: Theme.of(context).textTheme.titleSmall),
                if (skipped.length <= 10)
                  Text(skipped.cast<String>().map(changeName).join(' · '))
                else
                  SizedBox(
                    height: 144,
                    child: ListView.builder(
                      primary: false,
                      itemCount: skipped.length,
                      itemBuilder: (_, index) =>
                          Text(changeName(skipped[index] as String)),
                    ),
                  ),
              ],
              if (result?['applied'] == true) Text(strings.memorySyncComplete),
              if (error case final String message) SelectableText(message),
            ],
          ),
        ),
        actions: [
          TextButton(
            onPressed: busy || loadingSchedule
                ? null
                : () => Navigator.pop(context, applied),
            child: Text(local.closeButtonLabel),
          ),
          if (!exporting)
            TextButton(
              onPressed: ready ? () => sync() : null,
              child: Text(strings.memorySyncPreview),
            ),
          FilledButton(
            onPressed:
                !ready ||
                    (!exporting && revision == null) ||
                    result?['applied'] == true
                ? null
                : () => sync(revision: revision),
            child: Text(remote ? strings.memorySyncApply : title),
          ),
        ],
      ),
    );
  }
}
