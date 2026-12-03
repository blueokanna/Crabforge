import 'dart:convert';
import 'dart:io';

import 'package:file_selector/file_selector.dart';
import 'package:flutter/material.dart';

import 'backend_error.dart';
import 'language.dart';
import 'src/rust/api.dart' as api;

class NativePluginRegistry extends StatefulWidget {
  const NativePluginRegistry({
    super.key,
    required this.initialDirectory,
    this.initialIndex,
  });

  final String initialDirectory;
  final String? initialIndex;

  @override
  State<NativePluginRegistry> createState() => _NativePluginRegistryState();
}

class _NativePluginRegistryState extends State<NativePluginRegistry> {
  late String? _index = widget.initialIndex;
  late Future<Map<String, dynamic>>? _catalog = _index == null
      ? null
      : _browse(_index!);
  String _query = '';
  Object? _pickerError;

  Future<Map<String, dynamic>> _browse(String index) => api
      .nativePluginRegistry(index: index)
      .then((text) => jsonDecode(text) as Map<String, dynamic>);

  Future<void> _openIndex() async {
    try {
      final file = await openFile(
        initialDirectory: widget.initialDirectory,
        acceptedTypeGroups: [
          const XTypeGroup(label: 'JSON', extensions: ['json']),
        ],
      );
      if (!mounted || file == null) return;
      setState(() {
        _pickerError = null;
        _query = '';
        _index = file.path;
        _catalog = _browse(file.path);
      });
    } catch (error) {
      if (mounted) setState(() => _pickerError = error);
    }
  }

  Future<void> _install(Map<String, dynamic> entry) async {
    final index = _index!;
    final installed = await showDialog<bool>(
      context: context,
      barrierDismissible: false,
      builder: (_) => _InstallAdapter(index: index, entry: entry),
    );
    if (mounted && installed == true) Navigator.pop(context, true);
  }

  @override
  Widget build(BuildContext context) {
    final strings = context.strings;
    return AlertDialog(
      title: Text(strings.nativePluginRegistry),
      content: _pickerError != null
          ? Text(backendError(_pickerError!))
          : _catalog == null
          ? null
          : SizedBox(
              width: 570,
              height: 420,
              child: FutureBuilder(
                future: _catalog,
                builder: (context, snapshot) {
                  if (snapshot.hasError) {
                    return Text(backendError(snapshot.error!));
                  }
                  final catalog = snapshot.data;
                  if (snapshot.connectionState != ConnectionState.done ||
                      catalog == null) {
                    return const Center(child: CircularProgressIndicator());
                  }
                  final entries = (catalog['packages'] as List)
                      .cast<Map<String, dynamic>>()
                      .where(
                        (entry) =>
                            ['name', 'id', 'language', 'description'].any(
                              (field) => (entry[field] as String)
                                  .toLowerCase()
                                  .contains(_query),
                            ),
                      )
                      .toList();
                  return Column(
                    children: [
                      TextField(
                        key: ValueKey(_catalog),
                        decoration: InputDecoration(
                          labelText: strings.nativePluginSearch,
                        ),
                        onChanged: (query) =>
                            setState(() => _query = query.trim().toLowerCase()),
                      ),
                      const SizedBox(height: 12),
                      Expanded(
                        child: entries.isEmpty
                            ? Center(child: Text(strings.nativePluginNoResults))
                            : ListView.separated(
                                itemCount: entries.length,
                                separatorBuilder: (_, _) =>
                                    const Divider(height: 1),
                                itemBuilder: (context, index) {
                                  final entry = entries[index];
                                  final compatible =
                                      (entry['artifacts'] as List).any(
                                        (artifact) =>
                                            (artifact['os'] == catalog['os'] &&
                                                artifact['arch'] ==
                                                    catalog['arch']) ||
                                            (artifact['os'] == 'any' &&
                                                artifact['arch'] == 'any'),
                                      );
                                  final version =
                                      "${entry['language']} · ${entry['version']}";
                                  return ListTile(
                                    title: Text(entry['name'] as String),
                                    subtitle: Text(
                                      [
                                        version,
                                        if ((entry['description'] as String)
                                            .isNotEmpty)
                                          entry['description'] as String,
                                        if (!compatible)
                                          strings.nativePluginUnavailable,
                                      ].join('\n'),
                                    ),
                                    trailing: TextButton(
                                      onPressed: compatible
                                          ? () => _install(entry)
                                          : null,
                                      child: Text(strings.installPlugin),
                                    ),
                                  );
                                },
                              ),
                      ),
                    ],
                  );
                },
              ),
            ),
      actions: [
        TextButton(
          onPressed: _openIndex,
          child: Text(strings.nativePluginOpenIndex),
        ),
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: Text(strings.cancel),
        ),
      ],
    );
  }
}

class _InstallAdapter extends StatefulWidget {
  const _InstallAdapter({required this.index, required this.entry});

  final String index;
  final Map<String, dynamic> entry;

  @override
  State<_InstallAdapter> createState() => _InstallAdapterState();
}

class _InstallAdapterState extends State<_InstallAdapter> {
  final _pin = TextEditingController();
  static final _digest = RegExp(r'^[0-9a-fA-F]{64}$');
  String? _runtime;
  Object? _error;
  bool _busy = false;

  @override
  void dispose() {
    _pin.dispose();
    super.dispose();
  }

  Future<void> _selectRuntime() async {
    final file = await openFile(
      acceptedTypeGroups: [
        if (Platform.isWindows) const XTypeGroup(extensions: ['exe']),
      ],
    );
    if (mounted && file != null) setState(() => _runtime = file.path);
  }

  Future<void> _install() async {
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await api.installNativePlugin(
        index: widget.index,
        id: widget.entry['id'] as String,
        sha256: _pin.text.trim(),
        runtime: _runtime,
      );
      if (mounted) Navigator.pop(context, true);
    } catch (error) {
      if (mounted) setState(() => _error = error);
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final strings = context.strings;
    final needsRuntime = widget.entry['requires_runtime'] == true;
    final canInstall =
        !_busy &&
        _digest.hasMatch(_pin.text.trim()) &&
        (!needsRuntime || _runtime != null);
    return PopScope(
      canPop: !_busy,
      child: AlertDialog(
        title: Text(widget.entry['name'] as String),
        content: SizedBox(
          width: 430,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Text(strings.nativePluginTrust),
              const SizedBox(height: 12),
              TextField(
                controller: _pin,
                enabled: !_busy,
                autocorrect: false,
                decoration: InputDecoration(
                  labelText: strings.nativePluginDigest,
                ),
                onChanged: (_) => setState(() {}),
              ),
              if (needsRuntime) ...[
                const SizedBox(height: 12),
                OutlinedButton(
                  onPressed: _busy ? null : _selectRuntime,
                  child: Text(
                    _runtime ?? strings.nativePluginRuntime,
                    overflow: TextOverflow.ellipsis,
                  ),
                ),
              ],
              if (_error case final error?) ...[
                const SizedBox(height: 12),
                Text(
                  backendError(error),
                  style: TextStyle(color: Theme.of(context).colorScheme.error),
                ),
              ],
            ],
          ),
        ),
        actions: [
          TextButton(
            onPressed: _busy ? null : () => Navigator.pop(context),
            child: Text(strings.cancel),
          ),
          FilledButton(
            onPressed: canInstall ? _install : null,
            child: Text(strings.installPlugin),
          ),
        ],
      ),
    );
  }
}
