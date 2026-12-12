import 'dart:convert';

import 'package:flutter/material.dart';

import 'backend_error.dart';
import 'language.dart';
import 'material_symbols.dart';
import 'src/rust/api.dart' as api;

enum BackupAction { memories, syncGroups, exportGroups, importGroups }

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
  String? error;
  bool busy = false;
  bool applied = false;
  bool get remote =>
      widget.action == BackupAction.memories ||
      widget.action == BackupAction.syncGroups;

  @override
  void dispose() {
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
      final result = jsonDecode(
        widget.action == BackupAction.memories
            ? await api.synchronizeMemories(
                url: location,
                user: user.text,
                password: password.text,
                passphrase: passphrase.text,
                revision: revision,
              )
            : await api.transferAccountGroups(
                operation: switch (widget.action) {
                  BackupAction.importGroups => 'import',
                  BackupAction.exportGroups => 'export',
                  BackupAction.syncGroups => 'sync',
                  BackupAction.memories => throw StateError(
                    'Unexpected backup operation',
                  ),
                },
                location: location,
                user: remote ? user.text : null,
                password: remote ? password.text : null,
                passphrase: passphrase.text,
                revision: revision,
              ),
      ) as Map<String, dynamic>;
      if (!mounted) return;
      if (!remote &&
          (result['applied'] == true || result['exported'] != null)) {
        Navigator.pop(context, true);
        return;
      }
      setState(() {
        report = result;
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
              final before = List<String>.from(change['before'] ?? const []);
              final after = List<String>.from(change['after'] ?? const []);
              final lines = [
                for (final id in before)
                  if (!after.contains(id)) '− $id',
                for (final id in after)
                  if (!before.contains(id)) '+ $id',
              ];
              return ListTile(
                contentPadding: EdgeInsets.zero,
                title: Text(change['name']),
                subtitle: SelectableText(lines.join('\n')),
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
        !busy && passphrase.text.isNotEmpty && (!remote || destination != null);
    final title = switch (widget.action) {
      BackupAction.memories => strings.memorySync,
      BackupAction.syncGroups => strings.keyGroupSync,
      BackupAction.importGroups => strings.keyGroupImport,
      BackupAction.exportGroups => strings.keyGroupExport,
    };
    return PopScope(
      canPop: !busy,
      child: AlertDialog(
        title: Text(title),
        scrollable: true,
        content: SizedBox(
          width: 480,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              if (remote) ...[
                DropdownButtonFormField<_Storage>(
                  key: const ValueKey('backup-storage'),
                  initialValue: storage,
                  icon: const Icon(CrabforgeSymbols.arrowDropDown),
                  items: [
                    for (final value in _Storage.values)
                      DropdownMenuItem(value: value, child: Text(value.label)),
                  ],
                  onChanged: busy ? null : changeStore,
                ),
                const SizedBox(height: 12),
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
              const SizedBox(height: 12),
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
              if (result?['applied'] == true) Text(strings.memorySyncComplete),
              if (error case final String message) SelectableText(message),
            ],
          ),
        ),
        actions: [
          TextButton(
            onPressed: busy ? null : () => Navigator.pop(context, applied),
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
