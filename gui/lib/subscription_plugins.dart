import 'dart:convert';
import 'dart:io';

import 'package:file_selector/file_selector.dart';
import 'package:flutter/material.dart';

import 'backend_error.dart';
import 'language.dart';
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
  });

  final String plugin, provider;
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
                      final disabled = row['disabled'] == true;
                      final quotas = status?['quotas'] as List? ?? [];
                      final quotaText = quotas
                          .map((quota) {
                            final remaining =
                                quota['remaining_percent'] as num?;
                            final left = remaining == null
                                ? strings.subscriptionQuotaUnknown
                                : '${remaining.toStringAsFixed(1)}%';
                            final reset = quota['reset_at'] as int?;
                            final label = '${quota['id']}  $left';
                            if (reset == null) return label;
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
                        title: Text(row['id'] as String),
                        subtitle: Text(
                          disabled
                              ? strings.disabled
                              : connected
                              ? (quotaText.isEmpty
                                    ? strings.subscriptionQuotaUnknown
                                    : quotaText)
                              : status == null
                              ? (row['error'] as String? ??
                                    strings.subscriptionAccountUnavailable)
                              : strings.disconnected,
                        ),
                        trailing: TextButton(
                          onPressed: busy || disabled
                              ? null
                              : () =>
                                    authorize(row['id'] as String, !connected),
                          child: Text(
                            connected ? strings.disconnect : strings.connect,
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
