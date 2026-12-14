import 'dart:convert';
import 'dart:io';

import 'package:file_selector/file_selector.dart';
import 'package:flutter/material.dart';

import 'backend_error.dart';
import 'language.dart';
import 'material_symbols.dart';
import 'src/rust/api.dart' as api;

Future<(String, String)?> copilotExecutables(BuildContext context) {
  String? adapter, runtime;
  return showDialog<(String, String)>(
    context: context,
    builder: (dialog) => StatefulBuilder(
      builder: (context, setState) {
        final strings = context.strings;
        Future<void> select(bool isRuntime) async {
          final file = await openFile(
            acceptedTypeGroups: [
              if (Platform.isWindows)
                const XTypeGroup(label: 'EXE', extensions: ['exe']),
            ],
          );
          if (file == null || !context.mounted) return;
          setState(() {
            if (isRuntime) {
              runtime = file.path;
            } else {
              adapter = file.path;
            }
          });
        }

        return AlertDialog(
          title: Text(strings.connectCopilot),
          content: SizedBox(
            width: 440,
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(strings.subscriptionPluginTrust),
                TextButton(
                  onPressed: () => select(false),
                  child: Text(strings.copilotAdapterFile),
                ),
                if (adapter != null) SelectableText(adapter!),
                TextButton(
                  onPressed: () => select(true),
                  child: Text(strings.copilotRuntimeFile),
                ),
                if (runtime != null) SelectableText(runtime!),
              ],
            ),
          ),
          actions: [
            TextButton(
              onPressed: () => Navigator.pop(dialog),
              child: Text(strings.cancel),
            ),
            FilledButton(
              onPressed: adapter == null || runtime == null
                  ? null
                  : () => Navigator.pop(dialog, (adapter!, runtime!)),
              child: Text(MaterialLocalizations.of(dialog).okButtonLabel),
            ),
          ],
        );
      },
    ),
  );
}

Future<String?> subscriptionPluginId(BuildContext context) {
  var value = '';
  return showDialog<String>(
    context: context,
    builder: (dialog) => AlertDialog(
      title: Text(dialog.strings.registerSubscriptionPlugin),
      content: TextField(
        autofocus: true,
        decoration: InputDecoration(
          labelText: dialog.strings.providerId,
          helperText: dialog.strings.subscriptionPluginTrust,
          helperMaxLines: 3,
        ),
        onChanged: (id) => value = id,
        onSubmitted: (id) => Navigator.pop(dialog, id.trim()),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(dialog),
          child: Text(dialog.strings.cancel),
        ),
        FilledButton(
          onPressed: () => Navigator.pop(dialog, value.trim()),
          child: Text(MaterialLocalizations.of(dialog).okButtonLabel),
        ),
      ],
    ),
  );
}

class SubscriptionPluginAccounts extends StatefulWidget {
  const SubscriptionPluginAccounts({
    super.key,
    required this.plugin,
    required this.provider,
    required this.onChanged,
    this.routingPlugins = const [],
  });

  final String plugin, provider;
  final List<String> routingPlugins;
  final Future<void> Function() onChanged;

  @override
  State<SubscriptionPluginAccounts> createState() => _PluginAccountsState();
}

class _PluginAccountsState extends State<SubscriptionPluginAccounts> {
  List<Map<String, dynamic>> accounts = [];
  bool busy = true, signingIn = false;
  String? error;

  @override
  void initState() {
    super.initState();
    load();
  }

  Future<void> load() async {
    try {
      final reply = await api.subscriptionPluginAccounts(plugin: widget.plugin);
      if (mounted) {
        setState(() {
          accounts = (jsonDecode(reply) as List).cast<Map<String, dynamic>>();
        });
      }
    } catch (e) {
      if (mounted) setState(() => error = backendError(e));
    } finally {
      if (mounted) setState(() => busy = false);
    }
  }

  Future<void> refreshCatalog() async {
    setState(() {
      busy = true;
      error = null;
    });
    try {
      await api.refreshProviderCatalog(id: widget.provider);
      await widget.onChanged();
      if (mounted) Navigator.pop(context);
    } catch (e) {
      if (mounted) {
        setState(() {
          busy = false;
          error = backendError(e);
        });
      }
    }
  }

  Future<void> authorize(String id, bool signIn) async {
    setState(() {
      busy = true;
      signingIn = signIn;
      error = null;
    });
    try {
      final changed = await api.authorizeSubscriptionPlugin(
        plugin: widget.plugin,
        account: id,
        signIn: signIn,
      );
      if (changed) {
        await api.refreshProviderCatalog(id: widget.provider);
        await widget.onChanged();
      }
    } catch (e) {
      if (mounted) setState(() => error = backendError(e));
    } finally {
      if (mounted) {
        setState(() => signingIn = false);
        await load();
      }
    }
  }

  Future<void> configure(Map<String, dynamic> row) async {
    final changes = await showDialog<Map<String, dynamic>>(
      context: context,
      builder: (_) => _AccountSettings(
        row: row,
        first: identical(row, accounts.first),
        routingPlugins: widget.routingPlugins,
      ),
    );
    if (!mounted || changes == null || changes.isEmpty) return;
    setState(() {
      busy = true;
      error = null;
    });
    try {
      await api.updateSubscriptionAccount(
        plugin: widget.plugin,
        account: row['id'] as String,
        changes: jsonEncode(changes),
      );
      if (changes.containsKey('enabled') ||
          changes.containsKey('excluded_models')) {
        await api.refreshProviderCatalog(id: widget.provider);
        await widget.onChanged();
      }
    } catch (e) {
      if (mounted) setState(() => error = backendError(e));
    } finally {
      if (mounted) await load();
    }
  }

  @override
  Widget build(BuildContext context) {
    final strings = context.strings;
    return PopScope(
      canPop: !busy,
      child: AlertDialog(
        title: Text(widget.provider),
        content: SizedBox(
          width: 440,
          child: SingleChildScrollView(
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                if (busy) const LinearProgressIndicator(),
                if (signingIn) Text(strings.subscriptionPluginBrowser),
                if (error != null)
                  Text(
                    error!,
                    style: TextStyle(
                      color: Theme.of(context).colorScheme.error,
                    ),
                  ),
                for (final row in accounts)
                  Builder(
                    builder: (context) {
                      final status = row['status'] as Map<String, dynamic>?;
                      final connected = status?['connected'] == true;
                      final legacy = widget.plugin == 'antigravity-plugin';
                      final disabled = row['disabled'] == true;
                      final models = status?['models'] as List? ?? [];
                      final quotas = status?['quotas'] as List? ?? [];
                      final quotaText = quotas
                          .map((quota) {
                            final remaining =
                                quota['remaining_percent'] as num?;
                            final left = remaining == null
                                ? strings.subscriptionQuotaUnknown
                                : '${remaining.toStringAsFixed(1)}%';
                            final reset = quota['reset_at'] as int?;
                            final label = [
                              quota['model'],
                              quota['id'],
                              left,
                            ].whereType<String>().join('  ');
                            if (reset == null ||
                                reset < 0 ||
                                reset > 253402300799) {
                              return label;
                            }
                            final time = DateTime.fromMillisecondsSinceEpoch(
                              reset * 1000,
                              isUtc: true,
                            ).toLocal();
                            final localizations = MaterialLocalizations.of(
                              context,
                            );
                            return '$label  ·  '
                                '${localizations.formatShortDate(time)} '
                                '${localizations.formatTimeOfDay(TimeOfDay.fromDateTime(time))}';
                          })
                          .toSet()
                          .join('\n');
                      return ListTile(
                        contentPadding: EdgeInsets.zero,
                        leading: IconButton(
                          tooltip: strings.providerAdvanced,
                          icon: const Icon(CrabforgeSymbols.edit),
                          onPressed: busy ? null : () => configure(row),
                        ),
                        title: Text(row['id'] as String),
                        subtitle: Text(
                          disabled
                              ? strings.disabled
                              : connected
                              ? [
                                  if (!legacy && models.isNotEmpty)
                                    '${strings.models} · ${models.length}',
                                  if (quotaText.isNotEmpty)
                                    quotaText
                                  else if (widget.plugin != 'opencode-zen-free')
                                    strings.subscriptionQuotaUnknown,
                                ].join('\n')
                              : status == null
                              ? (row['error'] as String? ??
                                    strings.subscriptionAccountUnavailable)
                              : strings.disconnected,
                        ),
                        trailing: TextButton(
                          onPressed:
                              busy ||
                                  (legacy
                                      ? status != null && !connected
                                      : disabled)
                              ? null
                              : () => authorize(
                                  row['id'] as String,
                                  !(legacy || connected),
                                ),
                          child: Text(
                            connected || legacy
                                ? strings.disconnect
                                : strings.connect,
                          ),
                        ),
                      );
                    },
                  ),
              ],
            ),
          ),
        ),
        actions: [
          if (widget.plugin != 'antigravity-plugin' &&
              accounts.any((row) => row['status']?['connected'] == true))
            FilledButton.tonalIcon(
              onPressed: busy ? null : refreshCatalog,
              icon: const Icon(CrabforgeSymbols.sync),
              label: Text(strings.readModels),
            ),
          TextButton(
            onPressed: busy
                ? null
                : () {
                    setState(() {
                      busy = true;
                      error = null;
                    });
                    load();
                  },
            child: Text(strings.reload),
          ),
          if (signingIn)
            TextButton(
              onPressed: api.cancelSubscriptionPluginLogin,
              child: Text(strings.cancel),
            ),
          TextButton(
            onPressed: busy ? null : () => Navigator.pop(context),
            child: Text(MaterialLocalizations.of(context).closeButtonLabel),
          ),
        ],
      ),
    );
  }
}

class _AccountSettings extends StatefulWidget {
  const _AccountSettings({
    required this.row,
    required this.first,
    required this.routingPlugins,
  });
  final List<String> routingPlugins;
  final Map<String, dynamic> row;
  final bool first;

  @override
  State<_AccountSettings> createState() => _AccountSettingsState();
}

class _AccountSettingsState extends State<_AccountSettings> {
  late bool enabled = widget.row['disabled'] != true;
  bool first = false;
  late String policy = widget.row['session_policy'] as String;
  late String routing = widget.row['routing'] as String? ?? 'default';
  late final cap = TextEditingController(
    text: widget.row['max_used_percent'].toString(),
  );
  late final originalCaps = Map<String, int>.from(
    widget.row['window_caps'] ?? {},
  );
  late final windows = <String, TextEditingController>{
    for (final id in <String>{
      ...originalCaps.keys,
      for (final q in widget.row['status']?['quotas'] as List? ?? const [])
        if (q['id'] case final String id
            when id.isNotEmpty &&
                id.trim() == id &&
                utf8.encode(id).length <= 256)
          id,
    })
      id: TextEditingController(text: originalCaps[id]?.toString()),
  };
  late final excluded = TextEditingController(
    text: (widget.row['excluded_models'] as List).join('\n'),
  );

  @override
  void dispose() {
    cap.dispose();
    for (final controller in windows.values) {
      controller.dispose();
    }
    excluded.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final strings = context.strings;
    final n = int.tryParse(cap.text.trim());
    final valid = n != null && n >= 1 && n <= 100;
    bool allowed(String value) {
      if (value.trim().isEmpty) return true;
      final amount = int.tryParse(value.trim());
      return amount != null && amount >= 1 && amount <= 100;
    }

    return AlertDialog(
      scrollable: true,
      title: Text(widget.row['id'] as String),
      content: SizedBox(
        width: 440,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            SwitchListTile(
              contentPadding: EdgeInsets.zero,
              title: Text(strings.pluginEnabled),
              value: enabled,
              onChanged: (v) => setState(() => enabled = v),
            ),
            if (!widget.first)
              CheckboxListTile(
                contentPadding: EdgeInsets.zero,
                title: Text(strings.accountFirst),
                value: first,
                onChanged: (v) => setState(() => first = v ?? false),
              ),
            TextField(
              controller: cap,
              keyboardType: TextInputType.number,
              decoration: InputDecoration(
                labelText: strings.accountCap,
                suffixText: '%',
                errorText: valid ? null : '1–100',
              ),
              onChanged: (_) => setState(() {}),
            ),
            for (final entry in windows.entries)
              Padding(
                padding: const EdgeInsets.only(top: 14),
                child: TextField(
                  controller: entry.value,
                  keyboardType: TextInputType.number,
                  decoration: InputDecoration(
                    labelText: '${strings.accountCap} · ${entry.key}',
                    hintText: '${n ?? 100}',
                    suffixText: '%',
                    errorText: allowed(entry.value.text) ? null : '1–100',
                  ),
                  onChanged: (_) => setState(() {}),
                ),
              ),
            const SizedBox(height: 14),
            TextField(
              controller: excluded,
              minLines: 2,
              maxLines: 5,
              decoration: InputDecoration(labelText: strings.accountExcluded),
            ),
            const SizedBox(height: 18),
            Text(
              strings.accountPool,
              style: Theme.of(context).textTheme.titleSmall,
            ),
            const SizedBox(height: 10),
            DropdownButtonFormField<String>(
              icon: const Icon(CrabforgeSymbols.arrowDropDown),
              isExpanded: true,
              initialValue: routing,
              decoration: InputDecoration(labelText: strings.routingStrategy),
              items: [
                for (final entry in {
                  'default': strings.inheritSetting,
                  'smart': strings.quotaSoonest,
                  'usage': strings.quotaLeastUsed,
                  'pace': strings.quotaPace,
                  'drain': strings.quotaDrain,
                  'pace-drain': strings.quotaPaceDrain,
                  'expiring': strings.routeExpiring,
                  'fast': strings.routeFast,
                  for (final id in widget.routingPlugins) id: id,
                  if (widget.row['routing'] case final String id
                      when id.contains('/'))
                    id: id,
                }.entries)
                  DropdownMenuItem(
                    value: entry.key,
                    child: Text(entry.value, overflow: TextOverflow.ellipsis),
                  ),
              ],
              onChanged: (v) => setState(() => routing = v!),
            ),
            const SizedBox(height: 14),
            DropdownButtonFormField<String>(
              icon: const Icon(CrabforgeSymbols.arrowDropDown),
              isExpanded: true,
              initialValue: policy,
              decoration: InputDecoration(labelText: strings.accountAffinity),
              items: [
                for (final entry in {
                  'off': strings.localAgentWebOff,
                  'prefer': strings.accountPrefer,
                  'auto': strings.thinkingAuto,
                  'session': strings.accountSession,
                  'strict': strings.accountStrict,
                }.entries)
                  DropdownMenuItem(
                    value: entry.key,
                    child: Text(entry.value, overflow: TextOverflow.ellipsis),
                  ),
              ],
              onChanged: (v) => setState(() => policy = v!),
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
          onPressed: !valid || windows.values.any((c) => !allowed(c.text))
              ? null
              : () {
                  final models = const LineSplitter()
                      .convert(excluded.text)
                      .map((m) => m.trim())
                      .where((m) => m.isNotEmpty)
                      .toSet()
                      .toList();
                  final edits = <String, int?>{};
                  for (final entry in windows.entries) {
                    final value = int.tryParse(entry.value.text.trim());
                    if (value != originalCaps[entry.key]) {
                      edits[entry.key] = value;
                    }
                  }
                  Navigator.pop(context, <String, dynamic>{
                    if (edits.isNotEmpty) 'window_caps': edits,
                    if (enabled == widget.row['disabled']) 'enabled': enabled,
                    if (first) 'first': true,
                    if (n != widget.row['max_used_percent'])
                      'max_used_percent': n,
                    if (models.join('\n') !=
                        (widget.row['excluded_models'] as List).join('\n'))
                      'excluded_models': models,
                    if (routing != (widget.row['routing'] ?? 'default'))
                      'routing': routing,
                    if (policy != widget.row['session_policy'])
                      'session_policy': policy,
                  });
                },
          child: Text(strings.save),
        ),
      ],
    );
  }
}
