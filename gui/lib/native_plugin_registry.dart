import 'dart:convert';
import 'dart:io';

import 'package:file_selector/file_selector.dart';
import 'package:flutter/material.dart';

import 'appearance.dart';
import 'backend_error.dart';
import 'integration_icon.dart';
import 'language.dart';
import 'material_symbols.dart';
import 'src/rust/api.dart' as api;

class NativePluginRegistry extends StatefulWidget {
  const NativePluginRegistry({
    super.key,
    required this.initialDirectory,
    this.initialIndex,
    this.registered = const {},
  });

  final Set<String> registered;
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

  Future<void> _install(Map<String, dynamic> entry, String digest) async {
    final index = _index!;
    final installed = await showDialog<bool>(
      context: context,
      barrierDismissible: false,
      builder: (_) => _InstallAdapter(
        index: index,
        entry: entry,
        bundledDigest: index == widget.initialIndex ? digest : null,
      ),
    );
    if (mounted && installed == true) {
      Navigator.pop(context, entry['id'] as String);
    }
  }

  Widget _card(Map<String, dynamic> entry, Map<String, dynamic> catalog) {
    final strings = context.strings;
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    final id = entry['id'] as String;
    final registered = widget.registered.contains(id);
    final artifacts = (entry['artifacts'] as List).cast<Map<String, dynamic>>();
    final artifact =
        artifacts
            .where(
              (a) => a['os'] == catalog['os'] && a['arch'] == catalog['arch'],
            )
            .firstOrNull ??
        artifacts
            .where((a) => a['os'] == 'any' && a['arch'] == 'any')
            .firstOrNull;
    final available = artifact != null;
    return Card.outlined(
      margin: EdgeInsets.zero,
      color: colors.surfaceContainerLow,
      shape: RoundedRectangleBorder(
        borderRadius: MaterialShape.largeIncreased,
        side: BorderSide(
          color: registered ? colors.primary : colors.outlineVariant,
        ),
      ),
      child: Padding(
        padding: const EdgeInsets.all(MaterialSpacing.large),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Row(
              children: [
                IntegrationEmblem(
                  active: registered,
                  child: IntegrationIcon.provider(id, size: 26),
                ),
                const SizedBox(width: MaterialSpacing.medium),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        entry['name'] as String,
                        style: theme.textTheme.titleMedium,
                      ),
                      Text(
                        "${(entry['language'] as String).toUpperCase()}  ·  v${entry['version']}",
                        style: theme.textTheme.labelMedium?.copyWith(
                          color: colors.onSurfaceVariant,
                        ),
                      ),
                    ],
                  ),
                ),
                if (registered)
                  Icon(CrabforgeSymbols.checkCircle, color: colors.primary),
              ],
            ),
            const SizedBox(height: MaterialSpacing.small),
            ConstrainedBox(
              constraints: BoxConstraints(
                minHeight: MediaQuery.textScalerOf(context).scale(40),
              ),
              child: Text(
                switch (id) {
                  'zcode' when _index == widget.initialIndex =>
                    strings.pluginStandardBilling,
                  'opencode-zen-free' when _index == widget.initialIndex =>
                    strings.pluginFreeModels,
                  _ => entry['description'] as String,
                },
                style: theme.textTheme.bodyMedium?.copyWith(
                  color: colors.onSurfaceVariant,
                ),
              ),
            ),
            const SizedBox(height: MaterialSpacing.small),
            if (registered)
              OutlinedButton.icon(
                onPressed: () => Navigator.pop(context, id),
                icon: const Icon(CrabforgeSymbols.manageAccounts),
                label: Text(strings.accountUsage),
              )
            else if (available)
              FilledButton.tonalIcon(
                onPressed: () => _install(entry, artifact['sha256'] as String),
                icon: const Icon(CrabforgeSymbols.download),
                label: Text(strings.installPlugin),
              )
            else
              Text(
                strings.nativePluginUnavailable,
                style: theme.textTheme.labelMedium,
              ),
          ],
        ),
      ),
    );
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
              width: 840,
              height: 600,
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
                          prefixIcon: const Icon(CrabforgeSymbols.search),
                          suffixText: "${catalog['os']} · ${catalog['arch']}",
                        ),
                        onChanged: (query) =>
                            setState(() => _query = query.trim().toLowerCase()),
                      ),
                      const SizedBox(height: 12),
                      Expanded(
                        child: entries.isEmpty
                            ? Center(child: Text(strings.nativePluginNoResults))
                            : LayoutBuilder(
                                builder: (context, constraints) {
                                  final columns =
                                      constraints.maxWidth >= 680 &&
                                          MediaQuery.textScalerOf(context)
                                                  .scale(16) <=
                                              20
                                      ? 2
                                      : 1;
                                  return ListView.separated(
                                    key: ValueKey(_query),
                                    itemCount: (entries.length / columns)
                                        .ceil(),
                                    separatorBuilder: (_, _) => const SizedBox(
                                      height: MaterialSpacing.medium,
                                    ),
                                    itemBuilder: (context, row) => Row(
                                      crossAxisAlignment:
                                          CrossAxisAlignment.start,
                                      children: [
                                        for (var i = 0; i < columns; i++) ...[
                                          if (i > 0)
                                            const SizedBox(
                                              width: MaterialSpacing.medium,
                                            ),
                                          Expanded(
                                            child:
                                                row * columns + i <
                                                    entries.length
                                                ? _card(
                                                    entries[row * columns + i],
                                                    catalog,
                                                  )
                                                : const SizedBox.shrink(),
                                          ),
                                        ],
                                      ],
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
  const _InstallAdapter({
    required this.index,
    required this.entry,
    this.bundledDigest,
  });

  final String? bundledDigest;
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
  bool _verified = false;
  bool _shareProfile = false;
  final _selected = <String>{};
  String get _id => widget.entry['id'] as String;
  List<String> get _profile => Platform.isWindows
      ? const ['USERPROFILE', 'APPDATA', 'LOCALAPPDATA']
      : const ['HOME'];
  List<String> get _variables => switch (_id) {
    'workbuddy' => const [
      'CODEBUDDY_API_KEY',
      'CODEBUDDY_INTERNET_ENVIRONMENT',
    ],
    'trae' => const ['TRAECLI_PERSONAL_ACCESS_TOKEN'],
    'qoder' => const ['QODER_PERSONAL_ACCESS_TOKEN'],
    'zcode' => const ['ZAI_API_KEY', 'ZHIPU_API_KEY'],
    _ => const [],
  };

  @override
  void initState() {
    super.initState();
    if (widget.entry['requires_runtime'] == true) _detectRuntime();
  }

  Future<void> _detectRuntime() async {
    try {
      final detected = await api.nativePluginRuntime(id: _id);
      if (mounted && _runtime == null && detected != null) {
        setState(() => _runtime = detected);
      }
    } catch (error) {
      if (mounted && _runtime == null) setState(() => _error = error);
    }
  }

  @override
  void dispose() {
    _pin.dispose();
    super.dispose();
  }

  Future<void> _selectRuntime() async {
    try {
      final file = await openFile(
        acceptedTypeGroups: [
          if (Platform.isWindows) const XTypeGroup(extensions: ['exe']),
        ],
      );
      if (!mounted || file == null) return;
      setState(() {
        _runtime = file.path;
        _error = null;
      });
    } catch (error) {
      if (mounted) setState(() => _error = error);
    }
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
        sha256: _verified ? widget.bundledDigest! : _pin.text.trim(),
        runtime: _runtime,
        environment: [
          if (_shareProfile) ..._profile,
          if (_id == 'zcode') 'ZCODE_MODEL',
          ..._selected,
        ],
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
        (_verified || _digest.hasMatch(_pin.text.trim())) &&
        (_id != 'zcode' || _selected.length == 1) &&
        (!needsRuntime || _runtime != null);
    return PopScope(
      canPop: !_busy,
      child: AlertDialog(
        title: Text(widget.entry['name'] as String),
        scrollable: true,
        content: SizedBox(
          width: 480,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Text(strings.nativePluginTrust),
              const SizedBox(height: 12),
              if (widget.bundledDigest case final digest?) ...[
                SelectableText(
                  digest,
                  style: Theme.of(context).textTheme.bodySmall,
                ),
                CheckboxListTile(
                  contentPadding: EdgeInsets.zero,
                  title: Text(strings.pluginVerifiedBundle),
                  value: _verified,
                  onChanged: _busy
                      ? null
                      : (value) => setState(() => _verified = value == true),
                ),
              ],
              if (!_verified)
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
              if (needsRuntime &&
                  const {
                    'workbuddy',
                    'trae',
                    'kiro',
                    'opencode-zen-free',
                    'qoder',
                  }.contains(_id))
                CheckboxListTile(
                  contentPadding: EdgeInsets.zero,
                  title: Text(strings.pluginLocalProfile),
                  subtitle: Text(_profile.join(' · ')),
                  value: _shareProfile,
                  onChanged: _busy
                      ? null
                      : (value) =>
                            setState(() => _shareProfile = value == true),
                ),
              if (_variables.isNotEmpty) ...[
                const SizedBox(height: MaterialSpacing.medium),
                if (_id == 'zcode') ...[
                  Text(strings.pluginStandardBilling),
                  const SizedBox(height: MaterialSpacing.small),
                ],
                Text(
                  [
                    strings.agentEnvironment,
                    if (_id == 'zcode') 'ZCODE_MODEL',
                  ].join(' · '),
                  style: Theme.of(context).textTheme.labelLarge,
                ),
                for (final variable in _variables)
                  CheckboxListTile(
                    dense: true,
                    contentPadding: EdgeInsets.zero,
                    title: Text(variable),
                    value: _selected.contains(variable),
                    onChanged: _busy
                        ? null
                        : (value) => setState(() {
                            if (_id == 'zcode') _selected.clear();
                            if (value == true) {
                              _selected.add(variable);
                            } else {
                              _selected.remove(variable);
                            }
                          }),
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
