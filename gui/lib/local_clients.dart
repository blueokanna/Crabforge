import 'dart:convert';
import 'dart:io';

import 'package:file_selector/file_selector.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import 'agy_usage.dart';
import 'appearance.dart';
import 'backend_error.dart';
import 'backup_dialog.dart';
import 'client_profiles.dart';
import 'integration_icon.dart';
import 'language.dart';
import 'material_symbols.dart';
import 'model_picker.dart';
import 'src/rust/api.dart' as api;

final _localClients = [
  (
    id: 'codex',
    name: 'Codex',
    preset: 'openai',
    profile: '.codex',
    launch: true,
  ),
  (
    id: 'claude',
    name: 'Claude Code',
    preset: 'anthropic',
    profile: '.claude',
    launch: true,
  ),
  (
    id: 'dsh',
    name: 'DeepSeek Harness',
    preset: 'deepseek',
    profile: '.dsh',
    launch: false,
  ),
  (
    id: 'workbuddy',
    name: 'WorkBuddy',
    preset: null,
    profile: '.workbuddy',
    launch: false,
  ),
  (
    id: 'antigravity',
    name: 'Antigravity',
    preset: 'google',
    profile: '.gemini/config',
    launch: false,
  ),
  (
    id: 'agy',
    name: 'Antigravity CLI',
    preset: 'google',
    profile: '.gemini/antigravity-cli',
    launch: true,
  ),
  (
    id: 'copilot',
    name: 'GitHub Copilot CLI',
    preset: null,
    profile: '.copilot',
    launch: true,
  ),
  (
    id: 'opencode',
    name: 'OpenCode',
    preset: null,
    profile: '.config/opencode',
    launch: true,
  ),
  (
    id: 'grok',
    name: 'Grok Build',
    preset: null,
    profile: '.grok',
    launch: true,
  ),
  (id: 'qwen', name: 'Qwen Code', preset: null, profile: '.qwen', launch: true),
  for (final (id, name) in const [
    // Antigravity also creates ~/.gemini. Require the actual Gemini CLI.
    ('gemini', 'Gemini CLI'),
    ('pi', 'Pi'),
    ('omp', 'Oh My Pi'),
    ('omo', 'OmO'),
    ('mu', 'mu'),
    ('prime-agent', 'Prime Agent'),
    ('crush', 'Crush'),
    ('deveco', 'DevEco Code'),
    ('goose', 'Goose'),
    ('kimi', 'Kimi Code'),
    ('mimocode', 'MiMo Code'),
    ('nanobot', 'nanobot'),
    ('vibe', 'Mistral Vibe'),
  ])
    (id: id, name: name, preset: null, profile: null, launch: true),
];

typedef ClientLocation = ({String? executable, bool profile});

const _installationGuides = {
  'codex',
  'agy',
  'gemini',
  'claude',
  'grok',
  'qwen',
};
const _nativeSetupClients = {
  'agy',
  'gemini',
  'antigravity',
  'opencode',
  'codex',
  'claude',
  'dsh',
  'grok',
  'qwen',
};

Future<String?> _nativeExecutable(String id) => api
    .desktopClientExecutable(client: id)
    .onError((error, stackTrace) => null);

// Resolve each card independently so a slow PATH entry or registry lookup
// does not delay setup for other clients. Keep the futures across rebuilds.
Map<String, Future<ClientLocation>> _clientLocations() {
  final env = Platform.environment;
  final home = env[Platform.isWindows ? 'USERPROFILE' : 'HOME'];
  final directories = {
    ...?env['PATH']?.split(Platform.isWindows ? ';' : ':'),
    if (home != null) ...['$home/.local/bin', '$home/.cargo/bin'],
    if (env['APPDATA'] case final appData?) '$appData/npm',
  };
  Future<ClientLocation> locate(
    String id,
    String? profileName,
    bool launch,
  ) async {
    final executable = launch
        ? await _nativeExecutable(id)
        : await _findExecutable(id, {
                if (id == 'antigravity') ...[
                  if (Platform.isWindows) ...[
                    if (env['LOCALAPPDATA'] case final local?)
                      '$local/Programs/Antigravity',
                    if (env['ProgramFiles'] case final programs?)
                      '$programs/Antigravity',
                  ],
                  if (Platform.isMacOS) ...[
                    '/Applications/Antigravity.app/Contents/MacOS',
                    if (home != null)
                      '$home/Applications/Antigravity.app/Contents/MacOS',
                  ],
                  if (Platform.isLinux) ...[
                    '/usr/share/antigravity',
                    '/opt/Antigravity',
                  ],
                ],
                ...directories,
              }) ??
              (id == 'dsh' && Platform.isWindows
                  ? await _findHarnessDesktop()
                  : null);
    if (profileName == null) return (executable: executable, profile: false);
    final profilePath =
        env[switch (id) {
          'codex' => 'CODEX_HOME',
          'claude' => 'CLAUDE_CONFIG_DIR',
          'dsh' => 'DSH_HOME',
          'agy' => 'ANTIGRAVITY_HOME',
          'copilot' => 'COPILOT_HOME',
          'opencode' => 'OPENCODE_CONFIG_DIR',
          'qwen' => 'QWEN_HOME',
          'grok' => 'GROK_HOME',
          _ => '',
        }];
    final profiles = {
      if (profilePath != null && profilePath.isNotEmpty) profilePath,
      if (id == 'opencode' && env['XDG_CONFIG_HOME'] != null)
        '${env['XDG_CONFIG_HOME']}/opencode',
      if (home != null) '$home/$profileName',
      if (home != null && id == 'antigravity') '$home/.antigravity',
      if (home != null && id == 'agy') ...[
        '$home/.gemini/antigravity',
        '$home/.antigravity',
      ],
    };
    final profile = (await Future.wait(
      profiles.map((path) => Directory(path).exists()),
    )).any((found) => found);
    return (executable: executable, profile: profile);
  }

  return {
    for (final client in _localClients)
      client.id: locate(client.id, client.profile, client.launch),
  };
}

Future<String?> _findHarnessDesktop() async {
  final systemRoot = Platform.environment['SystemRoot'];
  if (systemRoot == null) return null;
  try {
    final result = await Process.run(
      '$systemRoot/System32/WindowsPowerShell/v1.0/powershell.exe',
      [
        '-NoProfile',
        '-NonInteractive',
        '-Command',
        r'''
$paths = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*',
         'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*',
         'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Get-ItemProperty $paths -ErrorAction SilentlyContinue |
  Where-Object { $_.DisplayName -like 'DeepSeek Harness*' } |
  Select-Object -ExpandProperty DisplayIcon
''',
      ],
      stdoutEncoding: utf8,
    ).timeout(const Duration(seconds: 5));
    for (final line in const LineSplitter().convert(result.stdout as String)) {
      final path = line
          .trim()
          .replaceFirst(RegExp(r',\s*\d+$'), '')
          .replaceAll('"', '');
      if (path.toLowerCase().endsWith('.exe') && await File(path).exists()) {
        return path;
      }
    }
  } on Exception {
    return null;
  }
  return null;
}

Future<String?> _findExecutable(String binary, Set<String> paths) async {
  for (final directory in paths) {
    final path = directory.replaceAll('"', '');
    if (!(Platform.isWindows
        ? RegExp(r'^(?:[A-Za-z]:[/\\]|\\\\)').hasMatch(path)
        : path.startsWith('/'))) {
      continue;
    }
    for (final suffix in Platform.isWindows ? ['.exe', '.cmd'] : ['']) {
      final file = File('$path/$binary$suffix');
      final stat = await file.stat();
      if (stat.type == FileSystemEntityType.file &&
          (Platform.isWindows || stat.mode & 0x49 != 0)) {
        return file.path;
      }
    }
  }
  return null;
}

Future<void> _copy(BuildContext context, String value, String message) async {
  await Clipboard.setData(ClipboardData(text: value));
  if (context.mounted) {
    ScaffoldMessenger.of(context)
        .showSnackBar(SnackBar(content: Text(message)));
  }
}

class QuickClientSetup extends StatefulWidget {
  const QuickClientSetup({
    super.key,
    required this.providers,
    required this.models,
    required this.root,
    required this.canAdd,
    required this.running,
    required this.fixedPort,
    this.agySubagent = '',
    this.onConfigurationChanged,
  });

  final Map<String, String> providers;
  final List<String> models;
  final String? root;
  final bool canAdd;
  final bool running;
  final bool fixedPort;
  final String agySubagent;
  final Future<void> Function()? onConfigurationChanged;

  @override
  State<QuickClientSetup> createState() => _QuickClientSetupState();
}

class _QuickClientSetupState extends State<QuickClientSetup> {
  late var locations = _clientLocations();
  String? selectedModel;
  late String _subagent = widget.agySubagent;
  bool _savingRoute = false;
  String? _routeError;

  Future<void> _updateRoute([String? selection]) async {
    if (_savingRoute || selection == _subagent) return;
    setState(() {
      _savingRoute = true;
      _routeError = null;
    });
    try {
      final current = await api.agySubagent(
        previous: _subagent,
        selected: selection,
      );
      if (!mounted) return;
      if (selection != null && current != selection) {
        _routeError = context.strings.hookBackupChanged;
      }
      _subagent = current;
      await widget.onConfigurationChanged?.call();
    } catch (error) {
      _routeError = backendError(error);
    } finally {
      if (mounted) setState(() => _savingRoute = false);
    }
  }

  Future<void> _syncAgents() async {
    final applied = await showDialog<bool>(
      context: context,
      barrierDismissible: false,
      builder: (_) => const BackupDialog(action: BackupAction.syncAgents),
    );
    if (mounted && applied == true) await _updateRoute();
  }

  String _quote(String value) => Platform.isWindows
      ? "'${value.replaceAll("'", "''")}'"
      : "'${value.replaceAll("'", "'\\''")}'";

  String _gatewayCommand() {
    final suffix = Platform.isWindows ? '.exe' : '';
    final bin = File(Platform.resolvedExecutable).parent;
    final bundled =
        [bin, bin.parent, if (Platform.isMacOS) bin.parent.parent.parent]
            .map((dir) => File('${dir.path}/crabforge-cli$suffix'))
            .where((file) => file.existsSync())
            .firstOrNull;
    final launcher = bundled == null
        ? 'crabforge-cli'
        : '${Platform.isWindows ? '& ' : ''}${_quote(bundled.absolute.path)}';
    final directoryOverride = Platform.environment['CRABFORGE_HOME'];
    final dataDir = directoryOverride == null
        ? ''
        : ' --data-dir ${_quote(directoryOverride)}';
    return '$launcher$dataDir';
  }

  @override
  Widget build(BuildContext context) {
    final strings = context.strings;
    final model = selectedModel ?? widget.models.firstOrNull;
    return AlertDialog(
      title: Text(strings.quickClientSetup),
      scrollable: true,
      content: SizedBox(
        width: 560,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text(strings.quickClientSetupHelp),
            Wrap(
              spacing: MaterialSpacing.small,
              children: [
                if (widget.fixedPort) ...[
                  TextButton.icon(
                    onPressed: () => showDialog<void>(
                      context: context,
                      builder: (_) => ClientProfiles(
                        models: widget.models,
                        clients: {
                          for (final client in _localClients)
                            if (_nativeSetupClients.contains(client.id))
                              client.id: client.name,
                        },
                      ),
                    ),
                    icon: const Icon(CrabforgeSymbols.devices),
                    label: Text(strings.modelProfiles),
                  ),
                  TextButton.icon(
                    key: const ValueKey('agents-sync'),
                    onPressed: _savingRoute ? null : _syncAgents,
                    icon: const Icon(CrabforgeSymbols.sync),
                    label: Text(strings.syncAgents),
                  ),
                ],
                TextButton.icon(
                  key: const ValueKey('agent-files-sync'),
                  onPressed: () => showDialog<bool>(
                    context: context,
                    barrierDismissible: false,
                    builder: (_) =>
                        const BackupDialog(action: BackupAction.syncAgentFiles),
                  ),
                  icon: const Icon(CrabforgeSymbols.settings),
                  label: Text(strings.syncAgentFiles),
                ),
              ],
            ),
            if (widget.models.isNotEmpty) ...[
              const SizedBox(height: 16),
              ModelPickerField(
                value: model,
                label: strings.models,
                models: widget.models,
                onSelected: (model) => setState(() => selectedModel = model),
              ),
              const SizedBox(height: 8),
              Text(
                widget.fixedPort
                    ? strings.clientLaunchHelp
                    : strings.clientFixedPort,
              ),
            ],
            const SizedBox(height: 12),
            for (final client in _localClients)
              FutureBuilder<ClientLocation>(
                key: ValueKey(client.id),
                future: locations[client.id],
                builder: (context, snapshot) {
                  final pending =
                      snapshot.connectionState != ConnectionState.done;
                  final found = pending ? null : snapshot.data;
                  if (client.preset == null &&
                      client.id != 'workbuddy' &&
                      !_nativeSetupClients.contains(client.id) &&
                      found?.executable == null &&
                      found?.profile != true) {
                    return const SizedBox.shrink();
                  }
                  return Card.filled(
                    color: Theme.of(context).colorScheme.surfaceContainerLowest,
                    margin: const EdgeInsets.only(
                      bottom: MaterialSpacing.small,
                    ),
                    shape: const RoundedRectangleBorder(
                      borderRadius: MaterialShape.large,
                    ),
                    child: Padding(
                      padding: const EdgeInsets.all(MaterialSpacing.medium),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          ListTile(
                            contentPadding: EdgeInsets.zero,
                            leading: IntegrationEmblem(
                              active: found?.executable != null,
                              child: IntegrationIcon.client(
                                client.id,
                                size: 24,
                              ),
                            ),
                            title: Text(client.name),
                            titleTextStyle: Theme.of(context)
                                .textTheme
                                .titleMedium,
                            subtitle: Text(switch (found) {
                              null when pending => '…',
                              (executable: final String path, profile: _)
                                  when client.id == 'antigravity' ||
                                      path.toLowerCase().endsWith(
                                        'deepseek harness.exe',
                                      ) =>
                                strings.clientAppReady,
                              (executable: final String _, profile: _) =>
                                strings.clientCliReady,
                              (executable: null, profile: true) =>
                                strings.clientProfileFound,
                              _ =>
                                client.id == 'workbuddy'
                                    ? strings.clientConnectionSettings
                                    : strings.clientNotDetected,
                            }),
                          ),
                          if (client.id == 'agy' &&
                              (widget.models.isNotEmpty ||
                                  _subagent.isNotEmpty)) ...[
                            ModelPickerField(
                              key: const ValueKey('agy-subagent'),
                              label: strings.agySubagent,
                              models: widget.models,
                              value: _subagent,
                              noneLabel: strings.agyRequestedModel,
                              onSelected: _savingRoute ? null : _updateRoute,
                            ),
                            const SizedBox(height: MaterialSpacing.small),
                            Text(
                              strings.agySubagentHelp,
                              style: Theme.of(context).textTheme.bodySmall,
                            ),
                            if (_routeError case final message?)
                              Text(
                                message,
                                style: Theme.of(context).textTheme.bodySmall
                                    ?.copyWith(
                                      color: Theme.of(context)
                                          .colorScheme
                                          .error,
                                    ),
                              ),
                            const SizedBox(height: MaterialSpacing.small),
                          ],
                          if (client.id == 'agy')
                            _FastTools(key: ObjectKey(locations)),
                          Wrap(
                            spacing: MaterialSpacing.small,
                            runSpacing: MaterialSpacing.compact,
                            children: [
                              if (client.id == 'agy' &&
                                  found?.executable != null)
                                FilledButton.tonalIcon(
                                  onPressed: () => showDialog<void>(
                                    context: context,
                                    builder: (_) => const AntigravityQuota(),
                                  ),
                                  icon: const Icon(CrabforgeSymbols.terminal),
                                  label: Text(strings.accountUsage),
                                ),
                              if (!pending &&
                                  _installationGuides.contains(client.id) &&
                                  found?.executable == null)
                                TextButton(
                                  onPressed: () async {
                                    try {
                                      await api.openClientInstallation(
                                        client: client.id,
                                      );
                                    } catch (error) {
                                      if (context.mounted) {
                                        ScaffoldMessenger.of(
                                          context,
                                        ).showSnackBar(
                                          SnackBar(
                                            content: Text(backendError(error)),
                                          ),
                                        );
                                      }
                                    }
                                  },
                                  child: Text(strings.clientInstallGuide),
                                ),
                              if (widget.providers[client.preset]
                                  case final name? when widget.canAdd)
                                TextButton.icon(
                                  onPressed: () =>
                                      Navigator.pop(context, client.preset),
                                  icon: const Icon(CrabforgeSymbols.add),
                                  label: Text(strings.configureProvider(name)),
                                ),
                              if (widget.fixedPort &&
                                  model != null &&
                                  _nativeSetupClients.contains(client.id))
                                FilledButton.tonalIcon(
                                  key: ValueKey('configure-${client.id}'),
                                  onPressed: () => _nativeSetup(
                                    client.id,
                                    client.name,
                                    model,
                                  ),
                                  icon: const Icon(CrabforgeSymbols.link),
                                  label: Text(strings.configureClient),
                                ),
                              if (widget.fixedPort &&
                                  model != null &&
                                  client.launch &&
                                  found?.executable != null)
                                TextButton.icon(
                                  key: ValueKey('launch-${client.id}'),
                                  onPressed: () => _copy(
                                    context,
                                    '${_gatewayCommand()} agent ${client.id} ${_quote(model)}',
                                    strings.clientCommandCopied,
                                  ),
                                  icon: const Icon(
                                    CrabforgeSymbols.contentCopy,
                                  ),
                                  label: Text(strings.copyLaunchCommand),
                                ),
                              if (widget.root case final root?
                                  when model != null &&
                                      (client.id == 'dsh' ||
                                          client.id == 'workbuddy'))
                                TextButton.icon(
                                  onPressed: () => _connectionSettings(
                                    context,
                                    client.id,
                                    root,
                                    model,
                                  ),
                                  icon: const Icon(CrabforgeSymbols.link),
                                  label: Text(strings.clientConnectionSettings),
                                )
                              else if (widget.root case final root?)
                                TextButton(
                                  onPressed: () => _copy(
                                    context,
                                    '$root/agent/${client.id}',
                                    strings.rootCopied,
                                  ),
                                  child: Text(strings.copyRoot),
                                ),
                            ],
                          ),
                        ],
                      ),
                    ),
                  );
                },
              ),
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: _savingRoute
              ? null
              : () async {
                  setState(() => locations = _clientLocations());
                  await _updateRoute();
                },
          child: Text(strings.reload),
        ),
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: Text(MaterialLocalizations.of(context).closeButtonLabel),
        ),
      ],
    );
  }

  Future<void> _nativeSetup(String client, String name, String model) async {
    var saving = false;
    String? installedPath;
    var customFile = false;
    String? message;
    var webRun = '';
    final agy = client == 'agy';
    final launchProfile = agy || client == 'gemini';
    final levels = agy || client == 'grok'
        ? api.agentGatewayEfforts(client: client, model: model)
        : null;
    var effort = '';
    Widget dialog(
      BuildContext dialogContext,
      String? executable,
    ) => StatefulBuilder(
      builder: (context, update) {
        final strings = context.strings;
        Future<void> configure({required bool chooseFile}) async {
          update(() {
            saving = true;
            message = null;
          });
          try {
            final file = chooseFile ? await openFile() : null;
            if (chooseFile && file == null) return;
            final path = await api.configureGatewayClient(
              client: client,
              model:
                  const {
                    'codex',
                    'grok',
                    'qwen',
                    'antigravity',
                    'agy',
                    'gemini',
                    'claude',
                  }.contains(client)
                  ? model
                  : null,
              file: file?.path,
              effort: levels == null ? null : effort,
              webRun: webRun.isEmpty ? null : webRun,
            );
            if (context.mounted) {
              update(() {
                installedPath = path;
                customFile = chooseFile;
              });
            }
          } catch (error) {
            if (context.mounted) update(() => message = backendError(error));
          } finally {
            if (context.mounted) update(() => saving = false);
          }
        }

        final path = installedPath;
        final filename = path?.split(RegExp(r'[/\\]')).last;
        final harnessDesktop = client == 'dsh' && filename == 'settings.yaml';
        final variable = switch (client) {
          'antigravity' => 'AGY_LLM_GATEWAY_API_KEY',
          'dsh' when harnessDesktop => 'CRABFORGE_API_KEY',
          _ => 'CRABFORGE_GATEWAY_KEY',
        };
        final keyCommand = '${_gatewayCommand()} key';
        final keySetup = Platform.isWindows
            ? '\$env:$variable = ($keyCommand).Trim()'
            : 'export $variable="\$($keyCommand)"';
        final credentials = client == 'antigravity' && widget.root != null
            ? [
                for (final (name, value) in [
                  ('URL', '${widget.root}/agent/antigravity'),
                  ('WIRE_PROTOCOL', 'openai'),
                ])
                  Platform.isWindows
                      ? '\$env:AGY_LLM_GATEWAY_$name = ${_quote(value)}'
                      : 'export AGY_LLM_GATEWAY_$name=${_quote(value)}',
                keySetup,
              ].join('\n')
            : keySetup;
        final profile = !customFile
            ? ''
            : switch ((client, filename)) {
                ('codex', final String file) =>
                  ' --profile ${_quote(file.substring(0, file.length - '.config.toml'.length))}',
                ('claude' || 'grok' || 'qwen', final String _) =>
                  ' --profile ${_quote(path!)}',
                _ => '',
              };
        final shellCommand = switch ((client, filename)) {
          ('agy' || 'gemini' || 'codex' || 'claude' || 'grok' || 'qwen', _) =>
            '${_gatewayCommand()} agent $client --saved$profile',
          ('antigravity', final String _) when executable != null =>
            '$credentials\n${Platform.isWindows ? '& ' : ''}${_quote(executable)}',
          ('dsh', 'settings.yaml') when executable != null =>
            '$credentials\n${Platform.isWindows ? '& ' : ''}${_quote(executable)}',
          _ => credentials,
        };
        return PopScope(
          canPop: !saving,
          child: AlertDialog(
            title: Text(name),
            scrollable: true,
            content: SizedBox(
              width: 460,
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(switch (client) {
                    'agy' => strings.agyGatewayHelp,
                    'gemini' => strings.geminiGatewayHelp,
                    _ when path == null => strings.configureClientHelp,
                    'opencode' => strings.openCodeConfigured,
                    'dsh' => strings.harnessConfigured,
                    _ => strings.shellClientConfigured,
                  }),
                  if (launchProfile || client == 'grok') ...[
                    const SizedBox(height: MaterialSpacing.medium),
                    SelectableText(
                      model,
                      style: Theme.of(context).textTheme.titleMedium,
                    ),
                    if (path != null)
                      SelectableText(shellCommand)
                    else if (levels != null)
                      FutureBuilder<List<String>>(
                        future: levels,
                        builder: (context, snapshot) {
                          if (snapshot.hasError) {
                            return Text(backendError(snapshot.error!));
                          }
                          final menu = snapshot.data;
                          if (menu == null) {
                            return const LinearProgressIndicator();
                          }
                          if (menu.isEmpty) return const SizedBox.shrink();
                          return Padding(
                            padding: const EdgeInsets.only(
                              top: MaterialSpacing.large,
                            ),
                            child: DropdownButtonFormField<String>(
                              key: ValueKey('$client-effort'),
                              initialValue: effort,
                              isExpanded: true,
                              icon: const Icon(CrabforgeSymbols.arrowDropDown),
                              decoration: InputDecoration(
                                labelText: strings.thinkingLevels,
                              ),
                              items: [
                                for (final value in ['', ...menu])
                                  DropdownMenuItem(
                                    value: value,
                                    child: Text(switch (value) {
                                      '' => strings.thinkingAuto,
                                      'none' => strings.disabled,
                                      'minimal' => strings.thinkingMinimal,
                                      'low' => strings.thinkingLow,
                                      'medium' => strings.thinkingMedium,
                                      'high' => strings.thinkingHigh,
                                      'xhigh' => strings.thinkingExtraHigh,
                                      'max' => strings.thinkingMax,
                                      _ => value,
                                    }),
                                  ),
                              ],
                              onChanged: saving
                                  ? null
                                  : (v) => update(() => effort = v ?? ''),
                            ),
                          );
                        },
                      ),
                  ],
                  if (client == 'codex' && path == null) ...[
                    const SizedBox(height: 16),
                    DropdownButtonFormField<String>(
                      key: const ValueKey('codex-web-run'),
                      icon: const Icon(CrabforgeSymbols.arrowDropDown),
                      initialValue: webRun,
                      isExpanded: true,
                      decoration: InputDecoration(
                        labelText: 'Codex web.run',
                        helperText: strings.codexWebRunHelp,
                        helperMaxLines: 5,
                      ),
                      items: [
                        for (final (mode, label) in [
                          ('', strings.codexWebRunKeep),
                          ('live', strings.codexWebRunLive),
                          ('cached', strings.codexWebRunCached),
                          ('off', strings.disabled),
                        ])
                          DropdownMenuItem(value: mode, child: Text(label)),
                      ],
                      onChanged: saving
                          ? null
                          : (value) => update(() => webRun = value ?? ''),
                    ),
                  ],
                  if (path != null) ...[
                    const SizedBox(height: 12),
                    SelectableText(path),
                    const SizedBox(height: 8),
                    if (client == 'opencode' || client == 'dsh')
                      OutlinedButton.icon(
                        onPressed: () => _copyGatewayKey(context),
                        icon: const Icon(CrabforgeSymbols.contentCopy),
                        label: Text(strings.copyKey),
                      ),
                    if (client != 'opencode' &&
                        (client != 'dsh' ||
                            harnessDesktop && executable != null))
                      OutlinedButton.icon(
                        onPressed: () => _copy(
                          context,
                          shellCommand,
                          strings.clientCommandCopied,
                        ),
                        icon: const Icon(CrabforgeSymbols.contentCopy),
                        label: Text(strings.copyLaunchCommand),
                      ),
                  ],
                  if (message != null) ...[
                    const SizedBox(height: 12),
                    Text(
                      message!,
                      style: TextStyle(
                        color: Theme.of(context).colorScheme.error,
                      ),
                    ),
                  ],
                  if (saving) const LinearProgressIndicator(),
                ],
              ),
            ),
            actions: [
              TextButton(
                onPressed: saving ? null : () => Navigator.pop(dialogContext),
                child: Text(MaterialLocalizations.of(context).closeButtonLabel),
              ),
              if (path == null) ...[
                if (!launchProfile)
                  TextButton(
                    onPressed: saving
                        ? null
                        : () => configure(chooseFile: true),
                    child: Text(strings.chooseClientConfig),
                  ),
                FilledButton(
                  onPressed: saving ? null : () => configure(chooseFile: false),
                  child: Text(
                    launchProfile ? strings.save : strings.configureClient,
                  ),
                ),
              ],
            ],
          ),
        );
      },
    );
    // Setup can open on the first frame. If the executable is discovered
    // later, refresh the launch command without resetting the user's edits.
    final location = locations[client];
    await showDialog<void>(
      context: context,
      barrierDismissible: false,
      builder: (context) => client == 'antigravity' || client == 'dsh'
          ? FutureBuilder<ClientLocation>(
              future: location,
              builder: (context, snapshot) =>
                  dialog(context, snapshot.data?.executable),
            )
          : dialog(context, null),
    );
  }

  Future<void> _copyGatewayKey(BuildContext context) async {
    try {
      final key = await api.gatewayKey();
      if (context.mounted) await _copy(context, key, context.strings.keyCopied);
    } catch (error) {
      if (context.mounted) {
        ScaffoldMessenger.of(context)
            .showSnackBar(SnackBar(content: Text(backendError(error))));
      }
    }
  }

  Future<void> _connectionSettings(
    BuildContext context,
    String agent,
    String root,
    String model,
  ) => showDialog<void>(
    context: context,
    builder: (context) => AlertDialog(
      title: Text(agent == 'dsh' ? 'DeepSeek Harness' : 'WorkBuddy'),
      scrollable: true,
      content: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(
            agent == 'dsh'
                ? context.strings.harnessSetupHelp
                : context.strings.workBuddySetupHelp,
          ),
          const SizedBox(height: 12),
          SelectableText(
            agent == 'dsh'
                ? 'crabforge\n$root/agent/dsh/v1\nopenai-completions\n$model'
                : '$root/agent/workbuddy/v1/chat/completions\n$model',
          ),
          const SizedBox(height: 12),
          OutlinedButton.icon(
            onPressed: widget.running ? () => _copyGatewayKey(context) : null,
            icon: const Icon(CrabforgeSymbols.contentCopy),
            label: Text(context.strings.copyKey),
          ),
          if (!widget.running) Text(context.strings.harnessGatewayHelp),
        ],
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: Text(MaterialLocalizations.of(context).closeButtonLabel),
        ),
      ],
    ),
  );
}

class _FastTools extends StatefulWidget {
  const _FastTools({super.key});

  @override
  State<_FastTools> createState() => _FastToolsState();
}

class _FastToolsState extends State<_FastTools> {
  bool? _enabled;
  bool _busy = true;
  String? _error;

  @override
  void initState() {
    super.initState();
    _update();
  }

  Future<void> _update([bool? enabled]) async {
    if (enabled != null) setState(() => _busy = true);
    try {
      final value = await api.agyFastTools(enabled: enabled);
      if (mounted) {
        setState(() {
          _enabled = value;
          _busy = false;
          _error = null;
        });
      }
    } catch (error) {
      if (mounted) {
        setState(() {
          _error = backendError(error);
          _busy = false;
        });
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return SwitchListTile(
      key: const ValueKey('agy-fast-tools'),
      contentPadding: EdgeInsets.zero,
      title: Text(context.strings.agyFastTools),
      subtitle: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(context.strings.agyFastToolsHelp),
          if (_error case final message?)
            Text(
              message,
              style: theme.textTheme.bodySmall?.copyWith(
                color: theme.colorScheme.error,
              ),
            ),
        ],
      ),
      value: _enabled ?? false,
      onChanged: _busy || _enabled == null ? null : _update,
    );
  }
}

class AntigravityQuota extends StatefulWidget {
  const AntigravityQuota({super.key});

  @override
  State<AntigravityQuota> createState() => _AntigravityQuotaState();
}

class _AntigravityQuotaState extends State<AntigravityQuota> {
  static const _accountSettings = AgyUsage.accountSettings;
  static Map<String, String> get _accountEnvironment =>
      AgyUsage.accountEnvironment(Platform.environment, interactive: true);

  late final _executable = _nativeExecutable('agy');
  bool _launching = false;
  bool _failed = false;
  bool _sharedGateway = false;
  AgyUsage? _reading;
  AgyReport? _usage;

  @override
  void dispose() {
    _reading?.cancel();
    super.dispose();
  }

  Future<void> _refresh(String executable) async {
    if (_reading != null || _launching) return;
    final reading = AgyUsage();
    setState(() {
      _reading = reading;
      _failed = false;
      _usage = null;
    });
    try {
      _sharedGateway = await api.agySharedGateway();
      if (!mounted || _sharedGateway) return;
      _usage = await reading.read(executable, Platform.environment);
    } catch (_) {
      _failed = true;
    } finally {
      if (mounted) setState(() => _reading = null);
    }
  }

  Future<void> _launch(String executable, {bool manualSignIn = false}) async {
    if (_launching || _reading != null) return;
    final arguments = manualSignIn
        ? const ['login', '--no-browser']
        : const <String>[];
    setState(() {
      _launching = true;
      _failed = false;
      _usage = null;
    });
    try {
      _sharedGateway = await api.agySharedGateway();
      if (!mounted || (_sharedGateway && !manualSignIn)) return;
      final system = Platform.environment['SystemRoot'];
      if (Platform.isWindows && system != null) {
        final outcome = await Process.run(
          '$system/System32/WindowsPowerShell/v1.0/powershell.exe',
          [
            '-NoProfile',
            '-NonInteractive',
            '-Command',
            r'''
$ErrorActionPreference = 'Stop'
$settings = '"' + $env:CRABFORGE_AGY_SETTINGS.Replace('"', '\"') + '"'
$arguments = @('--settings', $settings)
if ($env:CRABFORGE_AGY_MANUAL_LOGIN -eq '1') { $arguments += @('login', '--no-browser') }
Start-Process -FilePath $env:CRABFORGE_AGY_EXECUTABLE -WorkingDirectory $env:USERPROFILE -ArgumentList $arguments
''',
          ],
          environment: {
            ..._accountEnvironment,
            'CRABFORGE_AGY_EXECUTABLE': executable,
            'CRABFORGE_AGY_SETTINGS': _accountSettings,
            if (manualSignIn) 'CRABFORGE_AGY_MANUAL_LOGIN': '1',
          },
          includeParentEnvironment: false,
        ).timeout(const Duration(seconds: 10));
        if (outcome.exitCode != 0) throw const ProcessException('agy', []);
      } else if (Platform.isLinux) {
        await _launchLinuxTerminal(executable, arguments);
      } else if (Platform.isMacOS) {
        final outcome = await Process.run(
          '/usr/bin/osascript',
          [
            '-e',
            r'''
on run argv
  set launchCommand to ""
  repeat with argument in argv
    set launchCommand to launchCommand & " " & quoted form of (contents of argument)
  end repeat
  tell application "Terminal"
    activate
    do script launchCommand
  end tell
end run
''',
            ...AgyUsage.terminalCommand(executable, arguments),
          ],
          environment: _accountEnvironment,
          includeParentEnvironment: false,
        ).timeout(const Duration(seconds: 10));
        if (outcome.exitCode != 0) throw const ProcessException('agy', []);
      }
    } catch (_) {
      _failed = true;
    } finally {
      if (mounted) setState(() => _launching = false);
    }
  }

  Future<void> _launchLinuxTerminal(
    String executable,
    List<String> command,
  ) async {
    for (final (terminal, arguments) in [
      ('xdg-terminal-exec', <String>[]),
      ('x-terminal-emulator', ['-e']),
      ('gnome-terminal', ['--']),
      ('konsole', ['-e']),
      ('xterm', ['-e']),
    ]) {
      try {
        await Process.start(
          terminal,
          [...arguments, ...AgyUsage.terminalCommand(executable, command)],
          mode: ProcessStartMode.detached,
          environment: _accountEnvironment,
          includeParentEnvironment: false,
          workingDirectory: Platform.environment['HOME'],
        );
        return;
      } on ProcessException {
        continue;
      }
    }
    throw const ProcessException('agy', []);
  }

  @override
  Widget build(BuildContext context) => FutureBuilder<String?>(
    future: _executable,
    builder: (context, snapshot) => AlertDialog(
      icon: const IntegrationIcon.client('agy', size: 32),
      title: Text('Antigravity CLI · ${context.strings.subscriptionUsage}'),
      scrollable: true,
      content: SizedBox(
        width: 520,
        child: Column(
          spacing: MaterialSpacing.medium,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            if (snapshot.connectionState != ConnectionState.done ||
                _reading != null)
              const LinearProgressIndicator(),
            if (snapshot.connectionState == ConnectionState.done &&
                !snapshot.hasData)
              Text(context.strings.clientNotDetected),
            Text(context.strings.agyUsageHelp),
            if (snapshot.hasData) Text(context.strings.agyAuthorizationHelp),
            if (_failed)
              Text(context.strings.agyLaunchFailed)
            else if (_sharedGateway)
              Text(context.strings.agySharedGateway),
            if (_usage case final result?)
              Card.filled(
                color: Theme.of(context).colorScheme.secondaryContainer,
                child: Padding(
                  padding: const EdgeInsets.all(MaterialSpacing.large),
                  child: SelectableText(
                    result.signedOut
                        ? context.strings.agySignInRequired
                        : result.text.isEmpty
                        ? context.strings.subscriptionQuotaUnknown
                        : result.text,
                    style: Theme.of(context).textTheme.bodyMedium?.copyWith(
                      color: Theme.of(context).colorScheme.onSecondaryContainer,
                    ),
                  ),
                ),
              ),
            Container(
              decoration: BoxDecoration(
                color: Theme.of(context).colorScheme.surfaceContainerLowest,
                borderRadius: MaterialShape.medium,
              ),
              padding: const EdgeInsets.all(MaterialSpacing.medium),
              child: Row(
                children: [
                  const Icon(CrabforgeSymbols.terminal),
                  const SizedBox(width: MaterialSpacing.medium),
                  const Expanded(child: SelectableText('agy usage --json')),
                  IconButton(
                    tooltip: context.strings.copyLaunchCommand,
                    icon: const Icon(CrabforgeSymbols.contentCopy),
                    onPressed: () => _copy(
                      context,
                      'agy usage --json',
                      context.strings.clientCommandCopied,
                    ),
                  ),
                ],
              ),
            ),
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: Text(MaterialLocalizations.of(context).closeButtonLabel),
        ),
        if (snapshot.connectionState == ConnectionState.done &&
            !snapshot.hasData)
          FilledButton.tonal(
            onPressed: () async {
              try {
                await api.openClientInstallation(client: 'agy');
              } catch (error) {
                if (context.mounted) {
                  ScaffoldMessenger.of(
                    context,
                  ).showSnackBar(SnackBar(content: Text(backendError(error))));
                }
              }
            },
            child: Text(context.strings.clientInstallGuide),
          ),
        if (snapshot.data case final executable?) ...[
          OutlinedButton.icon(
            onPressed: _reading != null || _launching
                ? null
                : () => _launch(executable, manualSignIn: true),
            icon: const Icon(CrabforgeSymbols.login),
            label: Text(context.strings.agyManualSignIn),
          ),
          FilledButton.tonalIcon(
            onPressed: _reading != null || _launching
                ? null
                : () => _refresh(executable),
            icon: const Icon(CrabforgeSymbols.refresh),
            label: Text(context.strings.usageRefresh),
          ),
          FilledButton(
            onPressed: _reading != null || _launching
                ? null
                : () => _launch(executable),
            child: Text(context.strings.agyOpenCli),
          ),
        ],
      ],
    ),
  );
}
