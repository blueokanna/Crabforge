import 'dart:convert';

import 'package:flutter/material.dart';

import 'appearance.dart';
import 'backend_error.dart';
import 'backup_dialog.dart';
import 'integration_icon.dart';
import 'language.dart';
import 'library_query.dart';
import 'material_symbols.dart';
import 'model_picker.dart';
import 'src/rust/api.dart' as api;

class ClientProfiles extends StatefulWidget {
  const ClientProfiles({
    super.key,
    required this.models,
    required this.clients,
  });

  final List<String> models;
  final Map<String, String> clients;

  @override
  State<ClientProfiles> createState() => _ClientProfilesState();
}

class _ClientProfilesState extends State<ClientProfiles> {
  final name = TextEditingController();
  final lists = <String, List<String>>{};
  Map<String, dynamic> saved = {};
  String? snapshot, selected, message;
  bool busy = false, dirty = false;

  @override
  void initState() {
    super.initState();
    reload();
  }

  @override
  void dispose() {
    name.dispose();
    super.dispose();
  }

  Future<void> run(Future<void> Function() task) async {
    setState(() {
      busy = true;
      message = null;
    });
    try {
      await task();
    } catch (error) {
      if (mounted) message = backendError(error);
    } finally {
      if (mounted) setState(() => busy = false);
    }
  }

  void select(String? key) {
    selected = key;
    name.text = key ?? '';
    lists.clear();
    if (key != null) {
      for (final entry in (saved[key] as Map).entries) {
        lists[entry.key as String] = List<String>.from(entry.value as List);
      }
    }
    dirty = false;
    message = null;
  }

  Future<void> reload() => run(() async {
    final text = await api.clientProfiles();
    final profiles = await decodeLibraryResult(text);
    if (!mounted) return;
    snapshot = text;
    saved = profiles;
    select(saved.containsKey(selected) ? selected : saved.keys.firstOrNull);
  });

  Future<void> synchronize() async {
    await showDialog<bool>(
      context: context,
      barrierDismissible: false,
      builder: (_) => const BackupDialog(action: BackupAction.syncProfiles),
    );
    if (mounted) await reload();
  }

  Future<void> save({bool remove = false}) => run(() async {
    final key = remove ? selected! : name.text.trim();
    final text = await api.saveClientProfile(
      previous: snapshot!,
      name: key,
      selections: remove
          ? null
          : jsonEncode({
              for (final e in lists.entries)
                if (e.value.isNotEmpty) e.key: e.value,
            }),
    );
    final profiles = await decodeLibraryResult(text);
    if (!mounted) return;
    snapshot = text;
    saved = profiles;
    select(remove ? saved.keys.firstOrNull : key);
  });

  Future<void> apply() => run(() async {
    final paths = await api.applyClientProfile(
      previous: snapshot!,
      name: selected!,
    );
    if (mounted) message = paths.join('\n');
  });

  void edit(VoidCallback change) => setState(() {
    change();
    dirty = true;
    message = null;
  });

  @override
  Widget build(BuildContext context) {
    final strings = context.strings;
    final key = name.text.trim();
    final canSave =
        !busy &&
        snapshot != null &&
        dirty &&
        key.isNotEmpty &&
        (key == selected || !saved.containsKey(key)) &&
        lists.values.any((models) => models.isNotEmpty);
    return PopScope(
      canPop: !busy,
      child: AlertDialog(
        title: Text(strings.modelProfiles),
        scrollable: true,
        content: SizedBox(
          width: 560,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Text(strings.modelProfileHelp),
              if (busy) const LinearProgressIndicator(),
              if (message != null) SelectableText(message!),
              const SizedBox(height: MaterialSpacing.medium),
              Wrap(
                spacing: MaterialSpacing.small,
                runSpacing: MaterialSpacing.compact,
                crossAxisAlignment: WrapCrossAlignment.center,
                children: [
                  for (final id in saved.keys)
                    ChoiceChip(
                      label: Text(id),
                      selected: selected == id,
                      onSelected: busy
                          ? null
                          : (_) => setState(() => select(id)),
                    ),
                  IconButton(
                    tooltip: strings.modelProfileName,
                    icon: const Icon(CrabforgeSymbols.add),
                    onPressed: busy ? null : () => setState(() => select(null)),
                  ),
                  IconButton(
                    tooltip: strings.reload,
                    icon: const Icon(CrabforgeSymbols.refresh),
                    onPressed: busy ? null : reload,
                  ),
                  TextButton.icon(
                    key: const ValueKey('profile-sync'),
                    icon: const Icon(CrabforgeSymbols.sync),
                    label: Text(strings.syncProfiles),
                    onPressed: busy || dirty ? null : synchronize,
                  ),
                ],
              ),
              TextField(
                controller: name,
                enabled: !busy,
                decoration: InputDecoration(
                  labelText: strings.modelProfileName,
                ),
                onChanged: (_) => edit(() {}),
              ),
              for (final client in widget.clients.entries) ...[
                const SizedBox(height: MaterialSpacing.large),
                Row(
                  children: [
                    IntegrationIcon.client(client.key),
                    const SizedBox(width: MaterialSpacing.small),
                    Expanded(
                      child: Text(
                        client.value,
                        style: Theme.of(context).textTheme.titleSmall,
                      ),
                    ),
                  ],
                ),
                Wrap(
                  spacing: MaterialSpacing.small,
                  runSpacing: MaterialSpacing.compact,
                  children: [
                    for (final model in lists[client.key] ?? const <String>[])
                      InputChip(
                        label: Text(model, overflow: TextOverflow.ellipsis),
                        selected: lists[client.key]!.first == model,
                        onSelected: busy
                            ? null
                            : (_) => edit(() {
                                lists[client.key]!
                                  ..remove(model)
                                  ..insert(0, model);
                              }),
                        onDeleted: busy
                            ? null
                            : () =>
                                  edit(() => lists[client.key]!.remove(model)),
                      ),
                  ],
                ),
                ModelPickerField(
                  label: strings.models,
                  models: widget.models.where(
                    (m) => !(lists[client.key]?.contains(m) ?? false),
                  ),
                  onSelected: busy
                      ? null
                      : (m) => edit(() => (lists[client.key] ??= []).add(m)),
                ),
              ],
            ],
          ),
        ),
        actions: [
          TextButton(
            onPressed: busy ? null : () => Navigator.pop(context),
            child: Text(MaterialLocalizations.of(context).closeButtonLabel),
          ),
          if (selected != null)
            TextButton(
              onPressed: busy || dirty ? null : () => save(remove: true),
              child: Text(strings.remove),
            ),
          TextButton(
            onPressed: canSave ? save : null,
            child: Text(strings.save),
          ),
          FilledButton(
            onPressed: busy || dirty || selected == null ? null : apply,
            child: Text(strings.applyModelProfile),
          ),
        ],
      ),
    );
  }
}
