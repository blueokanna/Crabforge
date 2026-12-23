import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:file_selector/file_selector.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import 'material_symbols.dart';
import 'appearance.dart';
import 'backend_error.dart';
import 'backup_dialog.dart';
import 'subscription_connection.dart';
import 'subscription_plugins.dart';
import 'agent_environment.dart';
import 'agent_files.dart';
import 'agent_hooks.dart';
import 'claude_plugins.dart';
import 'plugin_bundles.dart';
import 'agent_rules.dart';
import 'agent_sessions.dart';
import 'agent_skills.dart';
import 'collection_view.dart';
import 'editors.dart';
import 'integration_icon.dart';
import 'language.dart';
import 'local_agent.dart';
import 'local_clients.dart';
import 'model_picker.dart';
import 'client_compaction.dart';
import 'model_limits.dart';
import 'model_prices.dart';
import 'otel_settings.dart';
import 'gateway_keys.dart';
import 'group_templates.dart';
import 'omp_settings.dart';
import 'project_instructions.dart';
import 'project_mcp.dart';
import 'provider_limits.dart';
import 'route_activity.dart';
import 'l10n/app_localizations.dart';
import 'memory.dart';
import 'native_library.dart';
import 'native_plugin_registry.dart';
import 'src/rust/api.dart' as api;
import 'src/rust/frb_generated.dart';
import 'subscription_usage.dart';
import 'usage_history.dart';
import 'workspace.dart';
import 'workspace_motion.dart';

void main() {
  WidgetsFlutterBinding.ensureInitialized();
  final images = PaintingBinding.instance.imageCache;
  images.maximumSize = 160;
  images.maximumSizeBytes = 16 * 1024 * 1024;
  runApp(const CrabforgeApp());
}

bool personalAntigravity(JsonMap provider) =>
    provider['antigravity_subscription'] == true ||
    provider['subscription_plugin'] == 'antigravity-plugin';

Iterable<String> availableModels(JsonMap provider) {
  if (personalAntigravity(provider)) return const [];
  final delisted = Set<String>.from(
    provider['model_directory']?['delisted'] ?? [],
  );
  final models = (provider['models'] as List).cast<String>();
  if (provider['model_variants'] case final Map families) {
    for (final id in models) {
      if (families[id]?['ids'] case final List members) {
        delisted.addAll(members.cast<String>());
      }
    }
  }
  return models.where((model) => !delisted.contains(model));
}

bool managesModelDirectory(JsonMap provider) =>
    accountSubscription(provider) ||
    provider['remote_gateway'] == true ||
    provider['refresh_every'] != null ||
    provider['auto_include'] != null ||
    provider['model_directory'] != null;

bool accountSubscription(JsonMap provider) =>
    provider['codex_subscription'] == true ||
    provider['antigravity_subscription'] == true ||
    provider['subscription_plugin'] != null;

typedef _ProviderPreset = ({JsonMap provider, String? host, String searchText});

const _directApiPresetIds = {
  'openai',
  'deepseek',
  'zhipu-api',
  'perplexity',
  'volcengine-api',
  'qwen-cn',
  'tencent-hunyuan',
};

class CrabforgeApp extends StatefulWidget {
  const CrabforgeApp({super.key});
  @override
  State<CrabforgeApp> createState() => _CrabforgeAppState();
}

class _CrabforgeAppState extends State<CrabforgeApp> {
  String language = '';
  bool grid = false, writingLayout = false;
  WorkspaceFont font = WorkspaceFont.googleSans;
  Color? accent;
  final messenger = GlobalKey<ScaffoldMessengerState>();
  bool get hasSystemAccent =>
      !kIsWeb && defaultTargetPlatform == TargetPlatform.windows;
  BinaryMessenger get platformMessenger =>
      ServicesBinding.instance.defaultBinaryMessenger;

  late ThemeData lightTheme, darkTheme;
  (bool, bool)? accessibility;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final next = (
      MediaQuery.highContrastOf(context),
      desktopWorkspace && MediaQuery.disableAnimationsOf(context),
    );
    if (accessibility == next) return;
    accessibility = next;
    refreshThemes();
  }

  @override
  void initState() {
    super.initState();
    if (hasSystemAccent) {
      platformMessenger.setMessageHandler(systemAccentChannel, (message) async {
        restoreAccent(message);
        return null;
      });
      unawaited(loadAccent());
    }
    for (final (family, file) in const [
      ('Google Sans', 'GoogleSans-OFL.txt'),
      ('HarmonyOS Sans SC', 'HarmonyOS-Sans-LICENSE.txt'),
      ('Noto Sans KR', 'NotoSansKR-OFL.txt'),
      ('Material Symbols Rounded', 'MaterialSymbols-LICENSE.txt'),
    ]) {
      LicenseRegistry.addLicense(() async* {
        yield LicenseEntryWithLineBreaks(
          [family],
          await rootBundle.loadString('packages/crabforge_assets/fonts/$file'),
        );
      });
    }
  }

  @override
  void dispose() {
    if (hasSystemAccent) {
      platformMessenger.setMessageHandler(systemAccentChannel, null);
    }
    super.dispose();
  }

  Future<void> loadAccent() async {
    restoreAccent(await platformMessenger.send(systemAccentChannel, null));
  }

  void restoreAccent(ByteData? bytes) {
    final next = decodeSystemAccent(bytes);
    if (!mounted || accent == next) return;
    setState(() {
      accent = next;
      refreshThemes();
    });
  }

  void restoreFont(WorkspaceFont next) {
    if (font == next) return;
    setState(() {
      font = next;
      refreshThemes();
    });
  }

  void refreshThemes() {
    final (highContrast, reduceMotion) = accessibility!;
    ThemeData buildTheme(Brightness brightness) => workspaceTheme(
      brightness,
      font,
      accent: accent,
      highContrast: highContrast,
      reduceMotion: reduceMotion,
    );
    lightTheme = buildTheme(Brightness.light);
    darkTheme = buildTheme(Brightness.dark);
  }

  void restoreLayout(bool value) {
    if (grid != value) setState(() => grid = value);
  }

  Future<void> toggleLayout() async {
    if (writingLayout) return;
    final next = !grid;
    setState(() => writingLayout = true);
    try {
      await api.setUiLayout(grid: next);
      if (mounted) restoreLayout(next);
    } catch (e) {
      messenger.currentState?.showSnackBar(SnackBar(content: Text('$e')));
    } finally {
      if (mounted) setState(() => writingLayout = false);
    }
  }

  void selectLanguage(String code) {
    final selected = languageNames.containsKey(code) ? code : '';
    if (selected != language) setState(() => language = selected);
  }

  @override
  Widget build(BuildContext context) => MaterialApp(
    debugShowCheckedModeBanner: false,
    title: 'Crabforge',
    scaffoldMessengerKey: messenger,
    builder: (context, child) => WorkspaceMotion(
      child: CollectionLayout(
        grid: grid,
        toggle: writingLayout ? null : toggleLayout,
        child: child!,
      ),
    ),
    theme: lightTheme,
    darkTheme: darkTheme,
    themeAnimationDuration: Duration.zero,
    locale: language.isEmpty ? null : Locale(language),
    localizationsDelegates: AppLocalizations.localizationsDelegates,
    supportedLocales: AppLocalizations.supportedLocales,
    localeListResolutionCallback: (preferred, supported) {
      for (final locale in preferred ?? const <Locale>[]) {
        if (languageNames.containsKey(locale.languageCode)) {
          return Locale(locale.languageCode);
        }
      }
      return const Locale('en');
    },
    home: Console(
      language: language,
      onLanguage: selectLanguage,
      onLayoutLoaded: restoreLayout,
      font: font,
      onFont: restoreFont,
    ),
  );
}

class Console extends StatefulWidget {
  const Console({
    super.key,
    required this.language,
    required this.onLanguage,
    required this.onLayoutLoaded,
    required this.font,
    required this.onFont,
  });
  final String language;
  final ValueChanged<String> onLanguage;
  final ValueChanged<bool> onLayoutLoaded;
  final WorkspaceFont font;
  final ValueChanged<WorkspaceFont> onFont;
  @override
  State<Console> createState() => _ConsoleState();
}

class _ConsoleState extends State<Console> with WidgetsBindingObserver {
  int page = 0;
  int primaryPage = 0;
  static const primaryPages = [0, 1, 2, 3];
  String? snapshot, error;
  JsonMap settings = {}, status = {};
  List<RouteAttempt> routeAttempts = const [];
  Set<int> routePending = const {};
  Set<int> routeArrivals = const {};
  String? statusSnapshot;
  List<_ProviderPreset> presetCatalog = const [];
  List<_ProviderPreset> directApiPresets = const [];

  List<JsonMap> get presets => [
    for (final entry in presetCatalog) entry.provider,
  ];
  List<(String, String)> agents = [];
  Set<String> projectAgents = const {};
  String selectedAgent = 'claude';
  final routeSearch = TextEditingController();
  int? selectedAttempt;
  bool busy = false, reading = false, initialized = false;
  bool get grid => CollectionLayout.of(context).grid;
  Timer? timer;
  late String peerId;
  bool get running => status['running'] == true;
  List<JsonMap> providers = const [];
  Set<String> subscriptionProviders = const {};
  Map<String, String> catalogGroupRefs = const {};
  List<String>? cachedClientModels;
  List<String>? cachedSearchProviders;
  (List<String>, List<String>)? cachedGenerationModels;
  JsonMap groups = {};
  List<MapEntry<String, dynamic>> groupRows = const [];
  JsonMap expandedGroups = {};
  List<String> harnessGroups = [];
  List<String> routingPlugins = const [];
  List<String> displayMembers(String id) =>
      ((expandedGroups[id] ?? savedGroups[id] ?? groups[id] ?? const [])
              as List)
          .cast<String>();
  Map<String, String> publicGroupRefs = {};
  JsonMap get savedGroups => settings['groups'];
  Set<String> get hiddenGroups =>
      Set<String>.from(settings['hidden_auto_groups'] ?? []);
  Set<String> get disabledGroups =>
      Set<String>.from(settings['disabled_groups'] ?? []);
  Set<String> get rotatingGroups =>
      Set<String>.from(settings['rotating_groups'] ?? []);
  Map<String, dynamic> get groupWeights => settings['group_weights'] ?? {};
  Map<String, dynamic> get groupPicks => settings['group_picks'] ?? {};

  GroupStrategy groupStrategy(String? id) {
    if (id == null) return GroupStrategy.order;
    if (settings['group_quota']?[id] case final String mode) {
      return GroupStrategy(mode);
    }
    if (groupPicks.containsKey(id)) return GroupStrategy.manual;
    if (groupWeights.containsKey(id)) return GroupStrategy.weight;
    if (settings['rotating_groups']?.contains(id) == true) {
      return GroupStrategy.rotate;
    }
    return GroupStrategy.order;
  }

  ColorScheme get colors => Theme.of(context).colorScheme;
  final webSignInCard = GlobalKey();

  Uri? get clientOrigin {
    final address = (running ? status['address'] : null) ?? settings['listen'];
    final origin = Uri.parse('http://$address');
    if (origin.port == 0) return null;
    return switch (origin.host) {
      '0.0.0.0' => origin.replace(host: '127.0.0.1'),
      '::' => origin.replace(host: '::1'),
      _ => origin,
    };
  }

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    load();
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    timer?.cancel();
    routeSearch.dispose();
    providerSearch.dispose();
    presetSearch.dispose();
    presetScroll.dispose();
    super.dispose();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    schedule();
  }

  void schedule() {
    timer?.cancel();
    final lifecycle = WidgetsBinding.instance.lifecycleState;
    final visible =
        lifecycle == null ||
        lifecycle == AppLifecycleState.resumed ||
        lifecycle == AppLifecycleState.inactive;
    final manualGroups = running && page == 2 && groupPicks.isNotEmpty;
    final liveCatalog = running && catalogPage;
    if ((visible && (manualGroups || (running && page == 1))) ||
        (lifecycle == AppLifecycleState.resumed &&
            (liveCatalog ||
                (page == 3 && (running || status['tunnel'] != null))))) {
      timer = Timer.periodic(
        page == 1
            ? const Duration(milliseconds: 850)
            : const Duration(seconds: 3),
        (_) => refresh(),
      );
    }
  }

  bool get catalogPage => page == 0 || page == 2 || page == 4;

  Future<void> refresh() async {
    if (reading || busy) return;
    reading = true;
    try {
      final previous = snapshot;
      final previousStatus = statusSnapshot;
      final updatedStatus = await api.status();
      if (running && catalogPage) {
        final saved = await api.configuration();
        if (saved != previous) {
          final details = await configurationDetails(saved);
          if (mounted && catalogPage && !busy && snapshot == previous) {
            setState(() => applyConfiguration(saved, details));
          }
        }
      }
      if (mounted &&
          !busy &&
          previousStatus == statusSnapshot &&
          updatedStatus != statusSnapshot) {
        setState(() => applyStatus(updatedStatus));
        if (!running && status['tunnel'] == null) schedule();
      }
    } catch (e) {
      if (mounted) {
        timer?.cancel();
        notice('$e');
      }
    } finally {
      reading = false;
    }
  }

  Future<void> load() async {
    final revision = ++configurationRevision;
    setState(() {
      busy = true;
      error = null;
    });
    try {
      if (!initialized) {
        await RustLib.init(externalLibrary: bundledNativeLibrary());
        initialized = true;
      }
      final values = await Future.wait([
        api.configuration(),
        api.presets(),
        api.status(),
        api.nodeId(),
        api.agents(),
        api.uiLanguage(),
        api.uiLayout(),
        api.uiFont(),
      ]);
      final catalog = (jsonDecode(values[1]) as List)
          .cast<JsonMap>()
          .map((p) {
            final host = providerHost(p);
            return (
              provider: p,
              host: host,
              searchText: '${p['name']} ${p['id']} ${host ?? ''}'.toLowerCase(),
            );
          })
          .toList(growable: false);
      final direct = catalog
          .where((entry) => _directApiPresetIds.contains(entry.provider['id']))
          .toList(growable: false);
      final details = await configurationDetails(values[0]);
      final instructionAgents = await api.projectInstructionAgents();
      if (!mounted) return;
      widget.onLanguage(values[5]);
      widget.onLayoutLoaded(values[6] == 'grid');
      widget.onFont(WorkspaceFont.fromPreference(values[7]));
      setState(() {
        if (revision == configurationRevision) {
          applyConfiguration(values[0], details);
        }
        presetCatalog = catalog;
        directApiPresets = direct;
        applyStatus(values[2]);
        peerId = values[3];
        agents = [
          for (final item in jsonDecode(values[4]))
            (item[0] as String, item[1] as String),
        ];
        projectAgents = instructionAgents.toSet();
      });
      unawaited(readWebLoginStates());
      schedule();
    } catch (e) {
      if (mounted) {
        setState(() => error = '$e');
      }
    } finally {
      if (mounted) {
        setState(() => busy = false);
      }
    }
  }

  void notice(String s) {
    ScaffoldMessenger.of(context)
      ..hideCurrentSnackBar()
      ..showSnackBar(SnackBar(content: Text(s)));
  }

  Future<void> act(Future<void> Function() job) async {
    if (busy) return;
    setState(() => busy = true);
    try {
      await job();
    } catch (e) {
      if (mounted) notice(backendError(e));
    } finally {
      if (mounted) {
        setState(() => busy = false);
        schedule();
      }
    }
  }

  Future<void> save(JsonMap data) =>
      act(() => persist(snapshot!, jsonEncode(data)));

  Future<void> persist(String previous, String text) async {
    await api.saveConfiguration(previous: previous, text: text);
    await reloadConfiguration();
  }

  int configurationRevision = 0;

  Future<void> reloadConfiguration() async {
    final revision = ++configurationRevision;
    final s = await api.configuration();
    final details = await configurationDetails(s);
    if (mounted && revision == configurationRevision) {
      setState(() => applyConfiguration(s, details));
      unawaited(readWebLoginStates());
    }
  }

  Future<void> registerSubscriptionPlugin() async {
    final file = await openFile(
      acceptedTypeGroups: const [
        XTypeGroup(label: 'JSON', extensions: ['json']),
      ],
    );
    if (file == null || !mounted) return;
    final id = await subscriptionPluginId(context);
    if (id == null || id.isEmpty || !mounted) return;
    await act(() async {
      await api.registerSubscriptionPlugin(id: id, manifest: file.path);
      await reloadConfiguration();
    });
  }

  Future<void> browseNativePlugins() async {
    final executable = File(Platform.resolvedExecutable).parent;
    final directory = Platform.isMacOS
        ? executable.parent.parent.parent.path
        : executable.path;
    final bundled = File('$directory/native-plugins.json');
    final index = await bundled.exists() ? bundled.path : null;
    if (!mounted) return;
    final selected = await showDialog<String>(
      context: context,
      builder: (_) => NativePluginRegistry(
        initialDirectory: directory,
        initialIndex: index,
        registered: providers
            .map((p) => p['subscription_plugin'])
            .whereType<String>()
            .toSet(),
      ),
    );
    if (selected == null || !mounted) return;
    await act(reloadConfiguration);
    final provider = providers
        .where((p) => p['subscription_plugin'] == selected)
        .firstOrNull;
    if (mounted && provider != null) await openSubscriptionAccounts(provider);
  }

  Future<void> connectCopilot() async {
    const id = 'copilot-subscription';
    final configured = providers.any((p) => p['subscription_plugin'] == id);
    if (!configured) {
      final paths = await copilotExecutables(context);
      if (paths == null || !mounted) return;
      await act(() async {
        final directory = await Directory.systemTemp.createTemp('crabforge-');
        try {
          final manifest = await File('${directory.path}/copilot.json')
              .writeAsString(
                jsonEncode({
                  'version': 1,
                  'command': [paths.$1, paths.$2],
                  'text_prompt': true,
                  'accounts': [
                    {'id': 'main'},
                  ],
                }),
              );
          await api.registerSubscriptionPlugin(id: id, manifest: manifest.path);
          await reloadConfiguration();
        } finally {
          await directory.delete(recursive: true);
        }
      });
    }
    if (!mounted) return;
    for (final provider in providers) {
      if (provider['subscription_plugin'] == id) {
        await openSubscriptionAccounts(provider);
        break;
      }
    }
  }

  Future<void> openSubscriptionAccounts(JsonMap provider) => showDialog<void>(
    context: context,
    barrierDismissible: false,
    builder: (_) => SubscriptionPluginAccounts(
      routingPlugins: routingPlugins,
      plugin: provider['subscription_plugin'] as String,
      provider: provider['id'] as String,
      onChanged: reloadConfiguration,
    ),
  );

  Future<(JsonMap, Set<String>)> configurationDetails(String saved) async {
    final subscriptions = api.subscriptionUsageProviders(configuration: saved);
    final resolved = api.routeGroups(configuration: saved);
    final (routes, supported) = await (resolved, subscriptions).wait;
    return (jsonDecode(routes) as JsonMap, supported.toSet());
  }

  void applyConfiguration(String saved, (JsonMap, Set<String>) details) {
    final (resolved, subscriptions) = details;
    if (snapshot != saved) {
      cachedClientModels = null;
      cachedSearchProviders = null;
      cachedGenerationModels = null;
    }
    snapshot = saved;
    settings = jsonDecode(saved);
    providers = (settings['providers'] as List).cast<JsonMap>();
    subscriptionProviders = subscriptions;
    expandedGroups = resolved['expanded'] ?? {};
    harnessGroups = (resolved['harness_groups'] as List? ?? []).cast<String>();
    routingPlugins = (resolved['routing_plugins'] as List? ?? [])
        .cast<String>();
    groups = {
      for (final name in resolved['order']) name: resolved['members'][name],
    };
    groupRows = groups.entries.toList(growable: false);
    publicGroupRefs = Map<String, String>.from(resolved['public_refs']);
    catalogGroupRefs = {
      for (final name in groups.keys)
        name: publicGroupRefs['group/$name'] ?? 'group/$name',
    };
  }

  void applyStatus(String value) {
    final trackArrivals = statusSnapshot != null && page == 1;
    statusSnapshot = value;
    status = jsonDecode(value) as JsonMap;
    final previous = {for (final attempt in routeAttempts) attempt.id: attempt};
    routeAttempts = [
      for (final key in ['pending', 'attempts'])
        for (final row in (status.remove(key) as List? ?? []).cast<JsonMap>())
          if (previous[row['id']] case final attempt?
              when attempt.status == row['status'] &&
                  attempt.finished == (row['finished'] ?? true) &&
                  attempt.firstToken == row['first_token_ms'] &&
                  attempt.tokensPerSecond == row['tokens_per_second'] &&
                  attempt.served == row['served_model'] &&
                  attempt.sentModel == row['sent_model'] &&
                  attempt.credits == row['credits'] &&
                  attempt.tierAsked == row['tier_asked'] &&
                  attempt.tierSent == row['tier_sent'] &&
                  attempt.tierServed == row['tier_served'] &&
                  attempt.upstreamStop == row['upstream_stop'] &&
                  attempt.queued == (row['queued_ms'] ?? 0) &&
                  attempt.swapped == (row['swapped'] == true) &&
                  attempt.bodyError == row['body_error'] &&
                  attempt.account == row['account'] &&
                  attempt.gatewayKeyId == row['gateway_key_id'] &&
                  attempt.gatewayKey == row['gateway_key'] &&
                  attempt.usage == routeUsage(row['tokens']) &&
                  attempt.elapsed == (row['elapsed_ms'] ?? 0) &&
                  attempt.reason == (row['reason'] ?? ''))
            attempt
          else
            RouteAttempt(row),
    ];
    routePending = {};
    routeArrivals = {};
    for (final attempt in routeAttempts) {
      if (attempt.pending) {
        routePending.add(attempt.id);
      } else if (trackArrivals && (previous[attempt.id]?.pending ?? true)) {
        routeArrivals.add(attempt.id);
      }
    }
  }

  Future<void> copy(String s, String message) async {
    await Clipboard.setData(ClipboardData(text: s));
    if (mounted) notice(message);
  }

  Future<void> shareGroup(String id) async {
    final text = await api.sharedGroup(configuration: snapshot!, id: id);
    if (!mounted) return;
    try {
      await copy(text, context.strings.groupCopied);
    } on PlatformException {
      if (!mounted) return;
      await showDialog<void>(
        context: context,
        builder: (c) => AlertDialog(
          title: Text(c.strings.sharedGroupText),
          scrollable: true,
          content: SelectableText(text),
          actions: [
            TextButton(
              onPressed: () => Navigator.pop(c),
              child: Text(MaterialLocalizations.of(c).closeButtonLabel),
            ),
          ],
        ),
      );
    }
  }

  void navigate(int index) {
    if (index == page && !addingProvider) return;
    setState(() {
      page = index;
      addingProvider = false;
      if (primaryPages.contains(index)) primaryPage = index;
      routeArrivals = const {};
    });
    schedule();
    if (index == 0) unawaited(readWebLoginStates());
    if (running) refresh();
  }

  Future<bool> confirm(String label) async =>
      await showDialog<bool>(
        context: context,
        builder: (c) => AlertDialog(
          title: Text(context.strings.confirmRemove(label)),
          actions: [
            TextButton(
              onPressed: () => Navigator.pop(c, false),
              child: Text(context.strings.cancel),
            ),
            FilledButton(
              onPressed: () => Navigator.pop(c, true),
              child: Text(context.strings.remove),
            ),
          ],
        ),
      ) ??
      false;

  Future<void> provider([JsonMap? old, JsonMap? initialPreset]) async {
    final previous = snapshot!;
    final original = settings;
    final items = [...providers];
    final selection = await showDialog<ProviderSelection>(
      context: context,
      builder: (_) => ProviderEditor(
        presets: presets,
        provider: old,
        initialPreset: initialPreset,
      ),
    );
    if (selection == null || !mounted) return;
    final p = selection.configuration;
    if (old == null) {
      items.add(p);
    } else {
      items[items.indexOf(old)] = p;
    }
    final updated = jsonEncode({...original, 'providers': items});
    await act(() async {
      if (selection.key.isEmpty) {
        await persist(previous, updated);
      } else {
        await api.saveConfigurationWithProviderKey(
          previous: previous,
          text: updated,
          provider: p['id'],
          key: selection.key,
        );
        await reloadConfiguration();
      }
      if (old == null && mounted && addingProvider) {
        setState(() {
          providerSearch.clear();
          addingProvider = false;
        });
      }
    });
  }

  Future<List<String>?> clientModelChoices({bool search = false}) async {
    final saved = snapshot;
    if (saved == null || busy) return null;
    if (cachedClientModels != null &&
        (!search ||
            (cachedSearchProviders != null &&
                cachedGenerationModels != null))) {
      return cachedClientModels;
    }
    await act(() async {
      final (models, providers, generation) = await (
        cachedClientModels == null
            ? api.clientModels(configuration: saved)
            : Future.value(cachedClientModels!),
        search
            ? api.searchProviders(configuration: saved)
            : Future.value(cachedSearchProviders),
        search
            ? api.generationModels(configuration: saved)
            : Future.value(cachedGenerationModels),
      ).wait;
      if (mounted && saved == snapshot) {
        cachedClientModels = models;
        cachedSearchProviders = providers;
        cachedGenerationModels = generation;
      }
    });
    return search &&
            (cachedSearchProviders == null || cachedGenerationModels == null)
        ? null
        : cachedClientModels;
  }

  Future<void> quickClientSetup() async {
    final models = await clientModelChoices();
    if (!mounted || models == null) return;
    final selection = await showDialog<String>(
      context: context,
      builder: (_) => QuickClientSetup(
        providers: {
          for (final preset in presets)
            if (!providers.any((p) => p['id'] == preset['id']))
              preset['id'] as String: preset['name'] as String,
        },
        models: models,
        root: clientOrigin?.toString(),
        canAdd: !busy,
        running: running,
        fixedPort: Uri.parse('http://${settings['listen']}').port != 0,
        agySubagent: settings['agy_subagent'] ?? '',
        onConfigurationChanged: reloadConfiguration,
      ),
    );
    if (!mounted || selection == null) return;
    final preset = presets.where((item) => item['id'] == selection).firstOrNull;
    if (preset != null) await provider(null, preset);
  }

  Future<void> longConversations() async {
    final previous = snapshot!;
    final updated = await showDialog<JsonMap>(
      context: context,
      builder: (_) => ClientCompaction(
        config: jsonDecode(previous) as JsonMap,
        agents: agents,
      ),
    );
    if (mounted && updated != null) {
      await act(() => persist(previous, jsonEncode(updated)));
    }
  }

  Future<void> showUsage(String id) => showDialog<void>(
    context: context,
    builder: (_) => SubscriptionUsageDialog(
      provider: usageLabel(id),
      read: () => api.providerSubscriptionUsage(id: id),
    ),
  );

  String usageLabel(String id) => id == 'search:tavily' ? 'Tavily' : id;

  Future<void> renameProvider(String id) async {
    final previous = snapshot!;
    var name = id;
    final picked = await showDialog<String>(
      context: context,
      builder: (c) => AlertDialog(
        title: Text(c.strings.renameProvider),
        content: TextFormField(
          initialValue: id,
          autofocus: true,
          decoration: InputDecoration(labelText: c.strings.providerId),
          onChanged: (value) => name = value.trim(),
          onFieldSubmitted: (value) => Navigator.pop(c, value.trim()),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(c),
            child: Text(c.strings.cancel),
          ),
          FilledButton(
            onPressed: () => Navigator.pop(c, name),
            child: Text(c.strings.save),
          ),
        ],
      ),
    );
    if (picked == null || picked == id || !mounted) return;
    await act(() async {
      try {
        await api.renameProvider(previous: previous, from: id, to: picked);
      } finally {
        await reloadConfiguration();
      }
    });
  }

  String? webSignInSite;
  bool webSignInOpen = false;
  final webConnected = <String, bool>{};
  final webStateReads = <String, Future<void>>{};
  final webStateRevision = <String, int>{};
  final providerSearch = TextEditingController();
  final presetSearch = TextEditingController();
  final presetScroll = ScrollController(keepScrollOffset: false);
  bool addingProvider = false;

  void openProviderCatalog() => setState(() {
    presetSearch.clear();
    addingProvider = true;
  });

  Future<void> readWebLoginStates() async {
    await Future.wait([
      for (final site
          in providers.map((p) => p['web_site']).whereType<String>().toSet())
        if (site != webSignInSite) readWebLoginState(site),
    ]);
  }

  Future<void> readWebLoginState(String site) =>
      webStateReads.putIfAbsent(site, () => loadWebLoginState(site));

  Future<void> loadWebLoginState(String site) async {
    final revision = webStateRevision[site];
    try {
      final connected = await api.webLoginState(site: site);
      if (mounted &&
          revision == webStateRevision[site] &&
          webConnected[site] != connected) {
        setState(() => webConnected[site] = connected);
      }
    } catch (_) {
      if (mounted &&
          revision == webStateRevision[site] &&
          webConnected.containsKey(site)) {
        setState(() => webConnected.remove(site));
      }
    } finally {
      webStateReads.remove(site);
    }
  }

  Future<void> refreshWebLoginState(String site) async {
    webStateRevision.update(site, (value) => value + 1, ifAbsent: () => 1);
    await webStateReads[site];
    if (mounted) await readWebLoginState(site);
  }

  void login(String site) {
    if (webSignInOpen) return;
    setState(() {
      addingProvider = false;
      providerSearch.clear();
      webSignInSite = site;
    });
    WidgetsBinding.instance.addPostFrameCallback((_) {
      final card = webSignInCard.currentContext;
      if (mounted && card != null) {
        unawaited(
          Scrollable.ensureVisible(
            card,
            duration: MaterialMotion.duration(card),
          ),
        );
      }
    });
  }

  Future<void> openWebSignIn({bool switchAccount = false}) => act(() async {
    final site = webSignInSite;
    if (site == null) return;
    try {
      await api.webLogin(site: site, switchAccount: switchAccount);
    } finally {
      if (mounted) await refreshWebLoginState(site);
    }
    if (mounted) {
      setState(() => webSignInOpen = true);
    }
  });

  Future<void> signOutWeb(String site) => act(() async {
    try {
      await api.webSignOut(site: site);
    } finally {
      if (mounted) await refreshWebLoginState(site);
    }
  });

  Future<void> closeWebSignIn(bool verify) => act(() async {
    final site = webSignInSite;
    String? warning;
    try {
      if (webSignInOpen) warning = await api.finishWebLogin(verify: verify);
    } finally {
      if (mounted && site != null) await refreshWebLoginState(site);
    }
    if (mounted) {
      setState(() {
        webSignInOpen = false;
        webSignInSite = null;
      });
    }
    if (!verify) return;
    await reloadConfiguration();
    if (mounted) {
      final strings = context.strings;
      notice(
        warning != null
            ? site == 'doubao'
                  ? '${strings.webLoginVerified} $warning'
                  : strings.webLoginCatalogWarning(warning)
            : site == 'doubao'
            ? strings.doubaoLoginVerified
            : strings.webLoginVerified,
      );
    }
  });

  Future<void> addWeb(String site) async {
    final id = '$site-web';
    await act(() async {
      if (!providers.any((p) => p['web_site'] == site)) {
        await persist(
          snapshot!,
          jsonEncode({
            ...settings,
            'providers': [
              ...providers,
              {
                'id': id,
                'web_site': site,
                'models': [id],
              },
            ],
          }),
        );
      }
      await readWebLoginState(site);
      if (mounted) {
        if (webConnected[site] == true) {
          setState(() => addingProvider = false);
        } else {
          login(site);
        }
      }
    });
  }

  Future<void> importOfflineModel() async {
    final file = await openFile(
      acceptedTypeGroups: [
        const XTypeGroup(label: 'GGUF', extensions: ['gguf']),
      ],
    );
    if (file == null || !mounted) return;
    var providerId = 'offline';
    var model = file.name.replaceFirst(
      RegExp(r'\.gguf$', caseSensitive: false),
      '',
    );
    final result = await showDialog<(String, String)>(
      context: context,
      builder: (context) => AlertDialog(
        scrollable: true,
        title: Text(context.strings.importOfflineModel),
        content: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            SelectableText(file.path),
            const SizedBox(height: 16),
            TextFormField(
              initialValue: providerId,
              decoration: InputDecoration(
                labelText: context.strings.providerId,
              ),
              onChanged: (value) => providerId = value.trim(),
            ),
            const SizedBox(height: 12),
            TextFormField(
              initialValue: model,
              decoration: InputDecoration(
                labelText: context.strings.offlineModelId,
              ),
              onChanged: (value) => model = value.trim(),
            ),
          ],
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context),
            child: Text(context.strings.cancel),
          ),
          FilledButton(
            onPressed: () => Navigator.pop(context, (providerId, model)),
            child: Text(context.strings.save),
          ),
        ],
      ),
    );
    if (result == null || !mounted) return;
    await act(() async {
      await api.importOfflineModel(
        provider: result.$1,
        model: result.$2,
        file: file.path,
      );
      await reloadConfiguration();
    });
  }

  Future<void> createFromTemplate() => act(() async {
    final previous = snapshot!;
    final templates =
        jsonDecode(await api.routingTemplates(configuration: previous)) as List;
    if (!mounted) return;
    final choice = await showDialog<TemplateChoice>(
      context: context,
      builder: (_) => GroupTemplates(templates: templates.cast<JsonMap>()),
    );
    if (!mounted || choice == null) return;
    final updated = await api.groupFromTemplate(
      configuration: previous,
      kind: choice.kind,
      name: choice.name,
    );
    await persist(previous, updated);
  });

  Future<void> group([String? id]) async {
    final value = await showDialog<GroupSelection>(
      context: context,
      builder: (_) => GroupEditor(
        agents: agents,
        configuration: snapshot!,
        patterns: List<String>.from(settings['group_match']?[id] ?? []),
        placed: List<String>.from(settings['group_placed']?[id] ?? []),
        followsTemplate: settings['group_templates']?[id] != null,
        name: id,
        note: settings['group_notes']?[id],
        firstContent: settings['group_first_content']?[id] ?? 0,
        patience: settings['group_patience']?[id] ?? 0,
        routingRules: {
          ...?settings['group_classifiers']?[id] as JsonMap?,
          'rules': settings['group_rules']?[id] ?? [],
        },
        listMembers: settings['group_unlists']?.contains(id) != true,
        off: List<String>.from(settings['group_off']?[id] ?? []),
        pick: groupPicks[id] ?? settings['group_last_picks']?[id],
        strategy: groupStrategy(id),
        routingPlugins: routingPlugins,
        affinity: settings['group_affinity']?[id] ?? '',
        tiers: settings['group_tiers']?[id] ?? const {},
        window: settings['group_context']?[id],
        weights: Map<String, int>.from(
          groupWeights[id] ?? settings['group_last_weights']?[id] ?? {},
        ),
        members: List<String>.from(savedGroups[id] ?? groups[id] ?? []),
        choices: [
          for (final p in providers)
            for (final m in availableModels(p)) '${p['id']}/$m',
          for (final g in groups.keys)
            if (g != id) publicGroupRefs['group/$g'] ?? 'group/$g',
        ],
      ),
    );
    if (value == null || !mounted) return;
    final name = value.name;
    if (id == null && groups.containsKey(name)) {
      notice(context.strings.duplicateGroup);
      return;
    }
    JsonMap base = settings;
    if (id != null && id != name) {
      try {
        base = jsonDecode(
          await api.renamedGroup(configuration: snapshot!, from: id, to: name),
        ) as JsonMap;
      } catch (e) {
        if (mounted) notice('$e');
        return;
      }
      if (!mounted) return;
    }
    final routingRules = value.routingRules['rules'] as List;
    final classifiers = {...value.routingRules}..remove('rules');
    await save({
      ...base,
      'groups': {...base['groups'] as JsonMap, name: value.members},
      ...clientLimitSettings(base, 'group/$name', value.clients),
      'group_quota': {
        for (final e in (base['group_quota'] as JsonMap? ?? {}).entries)
          if (e.key != name) e.key: e.value,
        if (value.strategy.usesQuota) name: value.strategy.wire,
      },
      'group_affinity': {
        for (final e in (base['group_affinity'] as JsonMap? ?? {}).entries)
          if (e.key != name) e.key: e.value,
        if (value.affinity.isNotEmpty) name: value.affinity,
      },
      'group_context': {
        for (final e in (base['group_context'] as JsonMap? ?? {}).entries)
          if (e.key != name) e.key: e.value,
        if (value.window != null) name: value.window,
      },
      'group_tiers': {
        for (final e in (base['group_tiers'] as JsonMap? ?? {}).entries)
          if (e.key != name) e.key: e.value,
        if (value.tiers.isNotEmpty) name: value.tiers,
      },
      'group_match': {
        ...?base['group_match'] as JsonMap?,
        name: value.patterns,
      },
      'group_placed': {
        ...?base['group_placed'] as JsonMap?,
        name: value.placed,
      },
      'group_notes': {...?base['group_notes'] as JsonMap?, name: value.note},
      'group_first_content': {
        for (final e in (base['group_first_content'] as JsonMap? ?? {}).entries)
          if (e.key != name) e.key: e.value,
        if (value.firstContent != 0) name: value.firstContent,
      },
      'group_patience': {
        for (final e in (base['group_patience'] as JsonMap? ?? {}).entries)
          if (e.key != name) e.key: e.value,
        if (value.patience != 0) name: value.patience,
      },
      'group_rules': {
        for (final e in (base['group_rules'] as JsonMap? ?? {}).entries)
          if (e.key != name) e.key: e.value,
        if (routingRules.isNotEmpty) name: routingRules,
      },
      'group_classifiers': {
        for (final e in (base['group_classifiers'] as JsonMap? ?? {}).entries)
          if (e.key != name) e.key: e.value,
        if (classifiers.isNotEmpty) name: classifiers,
      },
      'group_off': {...?base['group_off'] as JsonMap?, name: value.off},
      'group_unlists': [
        for (final g in base['group_unlists'] ?? [])
          if (g != name) g,
        if (!value.listMembers) name,
      ],
      'former_groups': {...?base['former_groups'] as JsonMap?}..remove(name),
      'hidden_auto_groups': [
        for (final g in base['hidden_auto_groups'] ?? [])
          if (g != name) g,
      ],
      'group_weights': {
        for (final e in (base['group_weights'] as JsonMap? ?? {}).entries)
          if (e.key != name) e.key: e.value,
        if (value.strategy == GroupStrategy.weight) name: value.weights,
      },
      'group_last_weights': {
        for (final e in (base['group_last_weights'] as JsonMap? ?? {}).entries)
          if (e.key != name) e.key: e.value,
        if (value.strategy != GroupStrategy.weight &&
            value.weights.values.any((w) => w > 1))
          name: {
            for (final e in value.weights.entries)
              if (e.value > 1) e.key: e.value,
          },
      },
      'group_picks': {
        for (final e in (base['group_picks'] as JsonMap? ?? {}).entries)
          if (e.key != name) e.key: e.value,
        if (value.strategy == GroupStrategy.manual) name: value.pick ?? '',
      },
      'group_last_picks': {
        for (final e in (base['group_last_picks'] as JsonMap? ?? {}).entries)
          if (e.key != name) e.key: e.value,
        if (value.strategy != GroupStrategy.manual && value.pick != null)
          name: value.pick,
      },
      'rotating_groups': [
        for (final g in base['rotating_groups'] ?? [])
          if (g != name) g,
        if (value.strategy == GroupStrategy.rotate) name,
      ],
    });
  }

  Future<void> limitProvider(JsonMap provider) => act(() async {
    final previous = snapshot!;
    final base = jsonDecode(previous) as JsonMap;
    final items = (base['providers'] as List).cast<JsonMap>();
    final id = provider['id'] as String;
    final index = items.indexWhere((p) => p['id'] == id);
    final accounts = jsonDecode(
      await api.manageGatewayKeys(
        action: 'provider-accounts',
        id: id,
        name: '',
        models: const [],
        accounts: const [],
      ),
    ) as List;
    if (!mounted) return;
    final updated = await showDialog<JsonMap>(
      context: context,
      builder: (_) => ProviderLimits(
        provider: items[index],
        accounts: accounts.cast<String>(),
      ),
    );
    if (mounted && updated != null) {
      items[index] = updated;
      await persist(previous, jsonEncode(base));
    }
  });

  Future<void> limitModel(String id) => act(() async {
    final previous = snapshot!;
    final base = jsonDecode(previous) as JsonMap;
    final values = jsonDecode(
      await api.modelSettings(configuration: previous, id: id),
    ) as JsonMap;
    if (!mounted) return;
    final result = await showDialog<String>(
      context: context,
      builder: (_) => ModelLimits(
        agents: agents,
        model: id,
        settings: values,
        configuration: base,
        apply: (edit) => api.changedModelSettings(
          configuration: jsonEncode({
            ...base,
            ...clientLimitSettings(base, id, edit.clients),
          }),
          id: id,
          edit: api.ModelEdit(
            context: edit.window,
            output: edit.output,
            alias: edit.alias,
            wire: edit.wire,
            listedId: edit.listedId,
            api: edit.api,
            tier: edit.tier,
            fastOffered: edit.fastOffered,
            agentTiers: edit.agentTiers.isEmpty ? null : edit.agentTiers,
          ),
        ),
      ),
    );
    if (mounted && result != null) await persist(previous, result);
  });

  Future<void> priceModel(String id) => act(() async {
    final previous = snapshot!;
    final prices = Map<String, dynamic>.from(
      settings['model_prices'] ?? const {},
    );
    final split = id.indexOf('/');
    final tiers = Map<String, dynamic>.from(
      settings['model_price_tiers'] ?? const {},
    );
    final fallback = '${id.substring(0, split)}/*';
    final inherited = id != fallback ? prices[fallback] : null;
    final catalog = id == fallback
        ? null
        : jsonDecode(await api.catalogPrice(configuration: previous, id: id))
              as JsonMap?;
    if (!mounted) return;
    final source = prices.containsKey(id) ? id : fallback;
    final changed = await showDialog<PriceEdit>(
      context: context,
      builder: (_) => ModelPrices(
        model: id,
        prices: prices[id],
        catalog: catalog?['prices'],
        inherited: inherited,
        tiers: List<JsonMap>.from(
          (prices.containsKey(source) ? tiers[source] : catalog?['tiers']) ??
              const [],
        ),
      ),
    );
    if (!mounted || changed == null) return;
    if (changed.prices.isEmpty) {
      prices.remove(id);
    } else {
      prices[id] = changed.prices;
    }
    if (changed.tiers.isEmpty) {
      tiers.remove(id);
    } else {
      tiers[id] = changed.tiers;
    }
    await persist(
      previous,
      jsonEncode({
        ...settings,
        'model_prices': prices,
        'model_price_tiers': tiers,
      }),
    );
  });

  Future<void> syncConfiguration(BackupAction action) async {
    await showDialog<bool>(
      context: context,
      builder: (_) => BackupDialog(action: action),
    );
    if (mounted) await act(reloadConfiguration);
  }

  Future<void> network() async {
    final models = await clientModelChoices(search: true);
    if (!mounted || models == null) return;
    final data = await showDialog<JsonMap>(
      context: context,
      builder: (_) => NetworkEditor(
        config: settings,
        models: models,
        searchProviders: cachedSearchProviders!,
        imageModels: cachedGenerationModels!.$1,
        videoModels: cachedGenerationModels!.$2,
      ),
    );
    if (data == null || !mounted) return;
    await act(() async {
      try {
        await api.saveConfiguration(
          previous: snapshot!,
          text: jsonEncode({...settings, ...data}),
        );
      } finally {
        // Settings are committed before the gateway updates project files.
        await reloadConfiguration();
      }
    });
  }

  Future<void> toggleGateway() => act(() async {
    await api.setRunning(on_: !running);
    final value = await api.status();
    if (mounted) setState(() => applyStatus(value));
  });

  Widget gatewayMenu(bool compact) {
    final strings = context.strings;
    return MenuAnchor(
      menuChildren: [
        MenuItemButton(
          onPressed: busy ? null : toggleGateway,
          leadingIcon: Icon(
            running ? CrabforgeSymbols.stop : CrabforgeSymbols.playArrow,
          ),
          child: Text(running ? strings.stop : strings.start),
        ),
        MenuItemButton(
          onPressed: () => navigate(4),
          leadingIcon: const Icon(CrabforgeSymbols.viewList),
          child: Text(strings.models),
        ),
        MenuItemButton(
          onPressed: () => navigate(5),
          leadingIcon: const Icon(CrabforgeSymbols.devices),
          child: Text(strings.clients),
        ),
      ],
      builder: (context, controller, _) => WorkspaceStatus(
        key: const ValueKey('gateway-menu'),
        expanded: controller.isOpen,
        running: running,
        label: running ? strings.running : strings.stopped,
        tooltip: strings.gateway,
        compact: compact,
        onPressed: () =>
            controller.isOpen ? controller.close() : controller.open(),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final pages = [
      (context.strings.providers, CrabforgeSymbols.vpnKey),
      (context.strings.routes, CrabforgeSymbols.altRoute),
      (context.strings.groups, CrabforgeSymbols.accountTree),
      (context.strings.gateway, CrabforgeSymbols.dns),
      (context.strings.models, CrabforgeSymbols.viewList),
      (context.strings.clients, CrabforgeSymbols.devices),
    ];
    final wide = MediaQuery.sizeOf(context).width >= workspaceWideBreakpoint;
    final ready = snapshot != null && error == null;
    final adding = page == 0 && addingProvider;
    final body = ready && page == 4
        ? ModelCatalog(
            grid: grid,
            onToggle: busy ? null : CollectionLayout.of(context).toggle,
            providers: providers,
            groupRefs: catalogGroupRefs,
            canEdit: !busy,
            onEdit: provider,
            onPrice: busy || running ? null : priceModel,
            onLimit: busy || running ? null : limitModel,
            onGroup: group,
          )
        : ready
        ? CustomScrollView(
            key: adding
                ? const PageStorageKey('add-provider')
                : PageStorageKey(page),
            controller: adding ? presetScroll : null,
            slivers: [
              SliverPadding(
                padding: EdgeInsets.symmetric(
                  horizontal: wide ? 36 : 16,
                  vertical: wide ? 30 : 22,
                ),
                sliver: SliverMainAxisGroup(
                  slivers: [
                    SliverList.list(
                      children: [
                        if (adding)
                          Align(
                            alignment: AlignmentDirectional.centerStart,
                            child: TextButton.icon(
                              onPressed: () => navigate(0),
                              icon: const Icon(CrabforgeSymbols.arrowBack),
                              label: Text(context.strings.providers),
                            ),
                          ),
                        WorkspaceHeader(
                          title: adding
                              ? context.strings.addProvider
                              : pages[page].$1,
                          detail: switch (page) {
                            0 when adding => context.strings.presetCount(
                              presetCatalog.length,
                            ),
                            0 => context.strings.providerCount(
                              providers.length,
                            ),
                            1 => context.strings.historyLimit,
                            _ => null,
                          },
                          actions: [
                            if (!adding)
                              LayoutToggle(
                                grid: grid,
                                onPressed: busy
                                    ? null
                                    : CollectionLayout.of(context).toggle,
                              ),
                            if ((page == 0 && !adding) || page == 3)
                              FilledButton.tonalIcon(
                                key: ValueKey(
                                  page == 0
                                      ? 'providers-sync'
                                      : 'settings-sync',
                                ),
                                onPressed: busy
                                    ? null
                                    : () => syncConfiguration(
                                        page == 0
                                            ? BackupAction.syncProviders
                                            : BackupAction.syncSettings,
                                      ),
                                icon: const Icon(CrabforgeSymbols.sync),
                                label: Text(
                                  page == 0
                                      ? context.strings.syncProviders
                                      : context.strings.syncSettings,
                                ),
                              ),
                            if (page == 0 || page == 2) ...[
                              FilledButton.icon(
                                onPressed:
                                    busy ||
                                        (page == 2 &&
                                            (running || providers.isEmpty))
                                    ? null
                                    : () {
                                        if (page == 0) {
                                          if (adding) {
                                            provider();
                                          } else {
                                            openProviderCatalog();
                                          }
                                        } else {
                                          group();
                                        }
                                      },
                                icon: const Icon(CrabforgeSymbols.add),
                                label: Text(
                                  page == 0
                                      ? adding
                                            ? context.strings.customProvider
                                            : context.strings.addProvider
                                      : context.strings.newGroup,
                                ),
                              ),
                            ],
                          ],
                        ),
                        if (running && page == 2) ...[
                          note(
                            context.strings.stopToEdit,
                            CrabforgeSymbols.lock,
                          ),
                          const SizedBox(height: 16),
                        ],
                      ],
                    ),
                    ...switch (page) {
                      0 => adding ? addProviderPage() : providerPage(),
                      1 => routesPage(),
                      2 => groupsPage(),
                      3 => gatewayPage(),
                      _ => agentPage(),
                    },
                  ],
                ),
              ),
            ],
          )
        : Center(
            child: error == null
                ? const CircularProgressIndicator()
                : Padding(
                    padding: const EdgeInsets.all(32),
                    child: Column(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        SelectableText(error!),
                        TextButton(
                          onPressed: busy ? null : load,
                          child: Text(context.strings.reload),
                        ),
                      ],
                    ),
                  ),
          );
    final languageMenu = PopupMenuButton<String>(
      key: const ValueKey('language-picker'),
      enabled: initialized && !busy,
      tooltip: context.strings.language,
      initialValue: widget.language,
      icon: const Icon(CrabforgeSymbols.language),
      onSelected: (code) => act(() async {
        await api.setUiLanguage(language: code);
        if (mounted) widget.onLanguage(code);
      }),
      itemBuilder: (_) => [
        workspaceMenuChoice(
          value: '',
          selected: widget.language.isEmpty,
          label: Text(context.strings.systemLanguage),
        ),
        for (final e in languageNames.entries)
          workspaceMenuChoice(
            value: e.key,
            selected: widget.language == e.key,
            label: Text(e.value),
          ),
      ],
    );
    return Scaffold(
      appBar: AppBar(
        toolbarHeight: wide ? 64 : 56,
        titleSpacing: wide ? 14 : 8,
        title: TextButton(
          style: TextButton.styleFrom(
            foregroundColor: colors.onSurface,
            padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
          ),
          onPressed: () => showAboutDialog(
            context: context,
            applicationName: 'Crabforge',
            applicationVersion: status['version'] as String?,
            applicationIcon: const CrabforgeMark(size: 48),
            children: const [
              Text('Google Sans · HarmonyOS Sans SC · Noto Sans KR'),
            ],
          ),
          child: const WorkspaceBrand(),
        ),
        actions: [
          languageMenu,
          PopupMenuButton<WorkspaceFont>(
            key: const ValueKey('font-picker'),
            enabled: initialized && !busy,
            tooltip: context.strings.interfaceFont,
            initialValue: widget.font,
            icon: const Icon(CrabforgeSymbols.formatSize),
            onSelected: (font) => act(() async {
              await api.setUiFont(font: font.preference);
              if (mounted) widget.onFont(font);
            }),
            itemBuilder: (_) => [
              for (final font in WorkspaceFont.values)
                workspaceMenuChoice(
                  value: font,
                  selected: widget.font == font,
                  label: Text(
                    font.label,
                    style: TextStyle(
                      fontFamily: font.family,
                      fontFamilyFallback: font.fallback,
                    ),
                  ),
                ),
            ],
          ),
          if (ready)
            IconButton(
              tooltip: context.strings.reloadConfig,
              onPressed: busy ? null : load,
              icon: const Icon(CrabforgeSymbols.refresh),
            ),
          if (ready) ...[
            if (wide)
              const VerticalDivider(width: 24, indent: 20, endIndent: 20)
            else
              const SizedBox(width: 4),
            gatewayMenu(
              MediaQuery.sizeOf(context).width < 640 ||
                  MediaQuery.textScalerOf(context).scale(16) >= 22,
            ),
          ],
          SizedBox(width: wide ? 16 : 8),
        ],
      ),
      bottomNavigationBar: wide
          ? null
          : NavigationBar(
              animationDuration: MaterialMotion.duration(context),
              selectedIndex: primaryPages.indexOf(primaryPage),
              onDestinationSelected: (index) => navigate(primaryPages[index]),
              destinations: [
                for (final index in primaryPages)
                  NavigationDestination(
                    icon: Icon(pages[index].$2),
                    selectedIcon: Icon(pages[index].$2, fill: 1),
                    label: pages[index].$1,
                  ),
              ],
            ),
      body: SafeArea(
        child: Padding(
          padding: wide
              ? const EdgeInsetsDirectional.only(end: 12, bottom: 12)
              : EdgeInsets.zero,
          child: Row(
            children: [
              if (wide)
                WorkspaceSidebar(
                  pages: pages,
                  primaryCount: primaryPages.length,
                  selectedIndex: page,
                  onSelected: navigate,
                ),
              Expanded(
                child: Material(
                  color: colors.brightness == Brightness.light
                      ? colors.surfaceContainerLowest
                      : colors.surface,
                  shape: wide ? workspacePanelShape(context) : null,
                  clipBehavior: wide ? Clip.antiAlias : Clip.hardEdge,
                  child: Center(
                    child: ConstrainedBox(
                      constraints: const BoxConstraints(maxWidth: 1360),
                      child: WorkspacePageTransition(
                        page: ready ? (adding ? 6 : page) : -1,
                        child: body,
                      ),
                    ),
                  ),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }

  Widget note(String text, IconData icon) => Card.filled(
    child: Padding(
      padding: const EdgeInsets.symmetric(horizontal: 18, vertical: 16),
      child: Row(
        children: [
          Icon(icon, color: colors.primary),
          const SizedBox(width: 16),
          Expanded(child: Text(text)),
        ],
      ),
    ),
  );
  Widget heading(String title) => Padding(
    padding: const EdgeInsets.only(top: 24, bottom: 12),
    child: Semantics(
      header: true,
      child: Text(
        title,
        style: Theme.of(context).textTheme.titleMedium
            ?.copyWith(fontWeight: FontWeight.w600),
      ),
    ),
  );
  Future<void> openLocalAgent() async {
    final models = [
      for (final provider in providers)
        if (provider['web_site'] == null)
          for (final model in availableModels(provider))
            '${provider['id']}/$model',
      ...harnessGroups,
    ];
    final webModels = [
      for (final provider in providers)
        if (webConnected[provider['web_site']] == true)
          for (final model in availableModels(provider))
            '${provider['id']}/$model',
    ];
    if (models.isEmpty && webModels.isEmpty) return;
    await showDialog<void>(
      context: context,
      barrierDismissible: false,
      builder: (_) => LocalAgent(models: models, webModels: webModels),
    );
  }

  Widget providerSearchBar(TextEditingController controller, String label) =>
      SearchBar(
        controller: controller,
        hintText: label,
        leading: const Icon(CrabforgeSymbols.search),
        onChanged: (_) => setState(() {}),
        trailing: [
          if (controller.text.isNotEmpty)
            IconButton(
              tooltip: MaterialLocalizations.of(context).clearButtonTooltip,
              onPressed: () => setState(controller.clear),
              icon: const Icon(CrabforgeSymbols.close),
            ),
        ],
      );

  List<Widget> addProviderPage() {
    final strings = context.strings;
    final query = presetSearch.text.trim().toLowerCase();
    final matches = query.isEmpty
        ? presetCatalog
        : presetCatalog
              .where((entry) => entry.searchText.contains(query))
              .toList(growable: false);
    return [
      SliverToBoxAdapter(
        child: providerSearchBar(presetSearch, strings.searchPresets),
      ),
      if (query.isEmpty) ...[
        SliverToBoxAdapter(child: heading(strings.accountUsage)),
        SliverToBoxAdapter(
          child: Padding(
            padding: const EdgeInsets.only(bottom: MaterialSpacing.large),
            child: LayoutBuilder(
              builder: (context, constraints) {
                final width = constraints.maxWidth;
                const gap = MaterialSpacing.medium;
                final together =
                    width >= 760 &&
                    MediaQuery.textScalerOf(context).scale(16) <= 20;
                final codexId =
                    providers
                            .where((p) => p['codex_subscription'] == true)
                            .firstOrNull?['id']
                        as String?;
                return Wrap(
                  spacing: gap,
                  runSpacing: gap,
                  children: [
                    for (final agy in [false, true])
                      SizedBox(
                        width: together ? (width - gap) / 2 : width,
                        child: SubscriptionConnection(
                          antigravity: agy,
                          onUsage: !agy && codexId != null
                              ? () => showUsage(codexId)
                              : null,
                          configured: providers.any(
                            (p) =>
                                p[agy
                                    ? 'antigravity_subscription'
                                    : 'codex_subscription'] ==
                                true,
                          ),
                          onConnected: reloadConfiguration,
                        ),
                      ),
                  ],
                );
              },
            ),
          ),
        ),
        SliverToBoxAdapter(
          child: Padding(
            padding: const EdgeInsets.only(bottom: MaterialSpacing.large),
            child: Align(
              alignment: AlignmentDirectional.centerStart,
              child: Wrap(
                spacing: 8,
                runSpacing: 8,
                children: [
                  OutlinedButton.icon(
                    onPressed: busy ? null : connectCopilot,
                    icon: const IntegrationIcon.client('copilot', size: 18),
                    label: Text(context.strings.connectCopilot),
                  ),
                  OutlinedButton.icon(
                    onPressed: busy ? null : browseNativePlugins,
                    icon: const Icon(CrabforgeSymbols.extension),
                    label: Text(context.strings.nativePluginRegistry),
                  ),
                  OutlinedButton.icon(
                    onPressed: busy ? null : registerSubscriptionPlugin,
                    icon: const Icon(CrabforgeSymbols.add),
                    label: Text(context.strings.registerSubscriptionPlugin),
                  ),
                  OutlinedButton.icon(
                    onPressed: busy || running ? null : importOfflineModel,
                    icon: const Icon(CrabforgeSymbols.fileDownload),
                    label: Text(strings.importOfflineModel),
                  ),
                ],
              ),
            ),
          ),
        ),
        SliverToBoxAdapter(child: webTransportPanel()),
      ],
      SliverList.list(
        children: [
          heading(strings.providerPresets),
          if (matches.isEmpty)
            note(strings.noMatchingProviders, CrabforgeSymbols.searchOff),
        ],
      ),
      CollectionSliver.builder(
        grid: true,
        minWidth: 234,
        height: 48,
        itemCount: matches.length,
        itemBuilder: (context, index) {
          final (provider: preset, :host, searchText: _) = matches[index];
          return CollectionTile(
            grid: true,
            title: collectionTitle(preset['name'] ?? preset['id']),
            leading: IntegrationIcon.configuredProvider(preset),
            detail: host == null
                ? null
                : Text(host, maxLines: 1, overflow: TextOverflow.ellipsis),
            onTap: busy ? null : () => provider(null, preset),
          );
        },
      ),
    ];
  }

  String? providerHost(JsonMap provider) {
    for (final value in (provider['endpoints'] as Map?)?.values ?? const []) {
      if (value is! String) continue;
      final uri = Uri.tryParse(value);
      if (uri == null || !uri.hasAuthority || uri.host.isEmpty) continue;
      final host = uri.host.contains(':') ? '[${uri.host}]' : uri.host;
      return uri.hasPort ? '$host:${uri.port}' : host;
    }
    return null;
  }

  List<Widget> providerPage() {
    final strings = context.strings;
    final query = providerSearch.text.trim().toLowerCase();
    final disabled = Set<String>.from(
      settings['disabled_providers'] ?? const [],
    );
    final visible = query.isEmpty
        ? providers
        : providers
              .where(
                (p) =>
                    '${p['id']} ${providerHost(p) ?? ''} ${availableModels(p).join(' ')}'
                        .toLowerCase()
                        .contains(query),
              )
              .toList(growable: false);
    return [
      if (webSignInSite case final String site)
        SliverToBoxAdapter(child: webSignInPanel(site)),
      if (providers.isEmpty)
        SliverToBoxAdapter(
          child: note(context.strings.providerHelp, CrabforgeSymbols.link),
        ),
      if (providers.isNotEmpty)
        SliverList.list(
          children: [
            providerSearchBar(providerSearch, strings.searchProviders),
            const SizedBox(height: MaterialSpacing.large),
            if (visible.isEmpty)
              note(strings.noMatchingProviders, CrabforgeSymbols.searchOff),
          ],
        ),
      CollectionSliver.builder(
        grid: grid,
        height: 118,
        itemCount: visible.length,
        itemBuilder: (context, index) {
          final p = visible[index];
          final id = p['id'] as String;
          final webSite = p['web_site'] as String?;
          final models = availableModels(p).length;
          final enabled = !disabled.contains(id);
          return CollectionTile(
            key: ValueKey('provider-$id'),
            grid: grid,
            title: collectionTitle(id),
            detail: Text(
              personalAntigravity(p)
                  ? context.strings.antigravitySubscriptionHelp
                  : [
                      ?providerHost(p),
                      if (webSite != null)
                        webConnected[webSite] == true
                            ? strings.webVerifiedStatus
                            : strings.webLogin,
                      if (models > 0)
                        strings.providerModelCount(models)
                      else
                        strings.noProviderModels,
                    ].join(' · '),
              maxLines: 2,
              overflow: TextOverflow.ellipsis,
            ),
            leading: IntegrationIcon.configuredProvider(p),
            onTap: busy || p['offline_gguf'] != null
                ? null
                : p['subscription_plugin'] is String
                ? () => openSubscriptionAccounts(p)
                : switch (p['web_site']) {
                    final String site
                        when webConnected[site] != true && !webSignInOpen =>
                      () => login(site),
                    null when accountSubscription(p) => openProviderCatalog,
                    null when !accountSubscription(p) => () => provider(p),
                    _ => null,
                  },
            actions: [
              if (webSite != null && webConnected[webSite] == true) ...[
                IconButton(
                  tooltip: context.strings.webSignOut,
                  icon: const Icon(CrabforgeSymbols.logout),
                  onPressed: busy || webSignInOpen
                      ? null
                      : () => signOutWeb(webSite),
                ),
                IconButton(
                  tooltip: context.strings.webSwitchAccount,
                  icon: const Icon(CrabforgeSymbols.manageAccounts),
                  onPressed: busy || webSignInOpen
                      ? null
                      : () {
                          login(webSite);
                          openWebSignIn(switchAccount: true);
                        },
                ),
              ] else if (webSite != null)
                IconButton(
                  tooltip: context.strings.webLogin,
                  icon: const Icon(CrabforgeSymbols.login),
                  onPressed: busy || webSignInOpen
                      ? null
                      : () => login(webSite),
                ),
              if (subscriptionProviders.contains(p['id']))
                IconButton(
                  tooltip: context.strings.subscriptionUsage,
                  icon: const Icon(CrabforgeSymbols.timeline),
                  onPressed: busy ? null : () => showUsage(p['id']),
                ),
              if (webSite != null
                  ? webSite == 'perplexity'
                  : managesModelDirectory(p))
                IconButton(
                  tooltip: context.strings.readModels,
                  icon: const Icon(CrabforgeSymbols.sync),
                  onPressed: busy
                      ? null
                      : () => act(() async {
                          await api.refreshProviderCatalog(id: p['id']);
                          await reloadConfiguration();
                        }),
                ),
              IconButton(
                key: ValueKey('provider-limits-${p['id']}'),
                tooltip: context.strings.providerLimits,
                icon: const Icon(CrabforgeSymbols.tune),
                onPressed: busy ? null : () => limitProvider(p),
              ),
              IconButton(
                tooltip: context.strings.renameProvider,
                icon: const Icon(CrabforgeSymbols.editSquare),
                onPressed: busy ? null : () => renameProvider(p['id']),
              ),
              IconButton(
                tooltip: context.strings.removeProvider,
                onPressed: busy
                    ? null
                    : () async {
                        if (await confirm(p['id']) && mounted) {
                          await save({
                            ...settings,
                            'providers': providers
                                .where((i) => i != p)
                                .toList(),
                            if (disabled.contains(id))
                              'disabled_providers': disabled
                                  .where((entry) => entry != id)
                                  .toList(),
                          });
                        }
                      },
                icon: const Icon(CrabforgeSymbols.delete),
              ),
              Tooltip(
                message: strings.providerRouting(id),
                child: Switch(
                  key: ValueKey('provider-routing-$id'),
                  value: enabled,
                  onChanged: busy
                      ? null
                      : (value) => save({
                          ...settings,
                          'disabled_providers': [
                            ...disabled.where((entry) => entry != id),
                            if (!value) id,
                          ],
                        }),
                ),
              ),
            ],
          );
        },
      ),
      SliverList.list(
        children: [
          const SizedBox(height: 16),
          Wrap(
            spacing: 8,
            runSpacing: 8,
            children: [
              OutlinedButton.icon(
                onPressed: busy ? null : quickClientSetup,
                icon: const Icon(CrabforgeSymbols.devices),
                label: Text(strings.quickClientSetup),
              ),
              OutlinedButton.icon(
                onPressed:
                    busy ||
                        !providers.any(
                          (p) =>
                              (p['web_site'] == null ||
                                  webConnected[p['web_site']] == true) &&
                              availableModels(p).isNotEmpty,
                        )
                    ? null
                    : openLocalAgent,
                icon: const Icon(CrabforgeSymbols.terminal),
                label: Text(context.strings.localAgent),
              ),
            ],
          ),
        ],
      ),
      SliverToBoxAdapter(
        child: Padding(
          padding: const EdgeInsets.only(top: 16),
          child: clientActionGroup(context.strings.accountUsage, [
            OutlinedButton.icon(
              onPressed: () => showDialog<void>(
                context: context,
                builder: (_) => const AntigravityQuota(),
              ),
              icon: const IntegrationIcon.client('agy', size: 18),
              label: const Text('Antigravity CLI'),
            ),
            for (final id in subscriptionProviders)
              OutlinedButton.icon(
                onPressed: busy ? null : () => showUsage(id),
                icon: id == 'search:tavily'
                    ? const Icon(CrabforgeSymbols.search)
                    : IntegrationIcon.configuredProvider(
                        providers.firstWhere((p) => p['id'] == id),
                        size: 18,
                      ),
                label: Text(usageLabel(id)),
              ),
          ]),
        ),
      ),
    ];
  }

  List<(String, String)> get webSites => [
    ('DeepSeek', 'deepseek'),
    ('ChatGLM', 'chatglm'),
    ('Perplexity', 'perplexity'),
    ('ChatGPT', 'chatgpt'),
    (context.strings.doubaoBrand, 'doubao'),
    (context.strings.qwenBrand, 'qwen'),
    (context.strings.yuanbaoBrand, 'yuanbao'),
  ];

  Future<void> chooseDirectApiProvider() async {
    final selected = await showDialog<JsonMap>(
      context: context,
      builder: (dialogContext) {
        final strings = dialogContext.strings;
        return AlertDialog(
          key: const ValueKey('direct-api-providers'),
          title: Text(strings.directApi),
          scrollable: true,
          content: SizedBox(
            width: 440,
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                for (final entry in directApiPresets)
                  ListTile(
                    leading: IntegrationIcon.configuredProvider(entry.provider),
                    title: Text(entry.provider['name'] as String),
                    subtitle: entry.host == null ? null : Text(entry.host!),
                    onTap: () => Navigator.pop(dialogContext, entry.provider),
                  ),
              ],
            ),
          ),
          actions: [
            TextButton(
              onPressed: () => Navigator.pop(dialogContext),
              child: Text(strings.cancel),
            ),
          ],
        );
      },
    );
    if (mounted && !busy && selected != null) {
      await provider(null, selected);
    }
  }

  Widget webTransportPanel() {
    final theme = Theme.of(context);
    final strings = context.strings;
    final apiPanel = Card.filled(
      color: colors.secondaryContainer,
      shape: RoundedRectangleBorder(
        borderRadius: MaterialShape.largeIncreased,
        side: MediaQuery.highContrastOf(context)
            ? BorderSide(color: colors.outline)
            : BorderSide.none,
      ),
      child: Padding(
        padding: const EdgeInsets.all(MaterialSpacing.inset),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          spacing: MaterialSpacing.medium,
          children: [
            Row(
              spacing: MaterialSpacing.small,
              children: [
                Icon(CrabforgeSymbols.dns, color: colors.onSecondaryContainer),
                Expanded(
                  child: Semantics(
                    header: true,
                    child: Text(
                      strings.directApi,
                      style: theme.textTheme.titleMedium?.copyWith(
                        color: colors.onSecondaryContainer,
                      ),
                    ),
                  ),
                ),
              ],
            ),
            Text(
              strings.directApiHelp,
              style: theme.textTheme.bodyMedium?.copyWith(
                color: colors.onSecondaryContainer,
              ),
            ),
            if (directApiPresets.isNotEmpty)
              FilledButton.tonalIcon(
                key: const ValueKey('choose-direct-api'),
                icon: const Icon(CrabforgeSymbols.chevronRight),
                iconAlignment: IconAlignment.end,
                onPressed: busy ? null : chooseDirectApiProvider,
                label: Text(strings.providerPresets),
              ),
          ],
        ),
      ),
    );
    final browserPanel = webProvidersPanel();
    return Padding(
      padding: const EdgeInsets.only(bottom: MaterialSpacing.large),
      child: LayoutBuilder(
        builder: (context, bounds) {
          const gap = MaterialSpacing.medium;
          if (bounds.maxWidth < 760 ||
              MediaQuery.textScalerOf(context).scale(16) > 20) {
            return Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              spacing: gap,
              children: [apiPanel, browserPanel],
            );
          }
          return Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            spacing: gap,
            children: [
              Expanded(flex: 2, child: apiPanel),
              Expanded(flex: 3, child: browserPanel),
            ],
          );
        },
      ),
    );
  }

  Widget webProvidersPanel() => Card.filled(
    color: Theme.of(context).colorScheme.surfaceContainerLow,
    shape: RoundedRectangleBorder(
      borderRadius: MaterialShape.largeIncreased,
      side: MediaQuery.highContrastOf(context)
          ? BorderSide(color: Theme.of(context).colorScheme.outline)
          : BorderSide.none,
    ),
    child: Padding(
      padding: const EdgeInsets.all(MaterialSpacing.inset),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Semantics(
            header: true,
            child: Text(
              context.strings.webProviders,
              style: Theme.of(context).textTheme.titleMedium,
            ),
          ),
          const SizedBox(height: MaterialSpacing.small),
          Text(
            context.strings.webHelp,
            style: Theme.of(context).textTheme.bodyMedium?.copyWith(
              color: Theme.of(context).colorScheme.onSurfaceVariant,
            ),
          ),
          const SizedBox(height: MaterialSpacing.medium),
          Wrap(
            spacing: 8,
            runSpacing: 8,
            children: [
              for (final (name, site) in webSites)
                OutlinedButton.icon(
                  onPressed:
                      busy ||
                          webSignInOpen ||
                          (providers.any((p) => p['web_site'] == site)
                              ? webConnected[site] == true
                              : providers.any((p) => p['id'] == '$site-web'))
                      ? null
                      : () => addWeb(site),
                  icon: IntegrationIcon.provider(site, web: true, size: 18),
                  label: Text(context.strings.webSite(name)),
                ),
            ],
          ),
        ],
      ),
    ),
  );

  Widget webSignInPanel(String site) => Card.outlined(
    key: webSignInCard,
    margin: const EdgeInsets.only(bottom: 16),
    child: Padding(
      padding: const EdgeInsets.all(20),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(
            context.strings.webSite(
              webSites.where((entry) => entry.$2 == site).firstOrNull?.$1 ??
                  site,
            ),
            style: Theme.of(context).textTheme.titleMedium,
          ),
          if (webSignInOpen) ...[
            const SizedBox(height: 8),
            Text(
              site == 'doubao'
                  ? context.strings.doubaoLoginHelp
                  : context.strings.loginHelp,
            ),
          ],
          const SizedBox(height: 12),
          Wrap(
            spacing: 8,
            runSpacing: 8,
            children: [
              FilledButton.tonal(
                onPressed: busy
                    ? null
                    : webSignInOpen
                    ? () => closeWebSignIn(true)
                    : openWebSignIn,
                child: Text(
                  webSignInOpen
                      ? context.strings.closeLogin
                      : context.strings.webLogin,
                ),
              ),
              TextButton(
                onPressed: busy ? null : () => closeWebSignIn(false),
                child: Text(context.strings.cancel),
              ),
            ],
          ),
        ],
      ),
    ),
  );
  Widget collectionTitle(String value) => Text(
    value,
    maxLines: grid ? 2 : null,
    overflow: grid ? TextOverflow.ellipsis : null,
  );

  List<Widget> groupsPage() => [
    SliverList.list(
      children: [
        Wrap(
          spacing: 8,
          children: [
            TextButton.icon(
              onPressed: busy || running ? null : createFromTemplate,
              icon: const Icon(CrabforgeSymbols.rule),
              label: Text(context.strings.routingTemplates),
            ),
            TextButton.icon(
              onPressed: busy || running ? null : importGroup,
              icon: const Icon(CrabforgeSymbols.fileDownload),
              label: Text(context.strings.importGroup),
            ),
          ],
        ),
        SwitchListTile(
          title: Text(context.strings.autoGroups),
          value: settings['no_auto_groups'] != true,
          onChanged: busy || running
              ? null
              : (enabled) => save({...settings, 'no_auto_groups': !enabled}),
        ),
      ],
    ),
    CollectionSliver(
      grid: grid,
      height: 60,
      children: [
        for (final name in hiddenGroups)
          ListTile(
            title: Text('group/$name'),
            trailing: TextButton(
              onPressed: busy || running
                  ? null
                  : () => save({
                      ...settings,
                      'hidden_auto_groups': [
                        ...hiddenGroups.where((g) => g != name),
                      ],
                    }),
              child: Text(context.strings.restoreGroup),
            ),
          ),
      ],
    ),
    if (groups.isEmpty)
      SliverToBoxAdapter(
        child: note(
          providers.isEmpty
              ? context.strings.groupNeedsProvider
              : context.strings.groupHelp,
          CrabforgeSymbols.accountTree,
        ),
      ),
    CollectionSliver.builder(
      grid: grid,
      height: 166,
      itemCount: groupRows.length,
      itemBuilder: (context, index) {
        final e = groupRows[index];
        final strategy = groupStrategy(e.key);
        final members = displayMembers(e.key);
        return CollectionTile(
          grid: grid,
          title: collectionTitle(
            [
              if (settings['group_labels']?[e.key] case final String label)
                label,
              publicGroupRefs['group/${e.key}'] ?? 'group/${e.key}',
            ].join(' · '),
          ),
          detail: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              if (settings['group_notes']?[e.key] case final String note)
                Text(note),
              if (strategy == GroupStrategy.manual)
                ModelPickerField(
                  label: context.strings.selectMember,
                  models: members,
                  value: members.contains(groupPicks[e.key])
                      ? groupPicks[e.key]
                      : members.firstOrNull,
                  onSelected: busy
                      ? null
                      : (value) => save({
                          ...settings,
                          'group_picks': {...groupPicks, e.key: value},
                        }),
                )
              else ...[
                if (strategy != GroupStrategy.order)
                  Text(
                    strategy.label(context),
                    style: Theme.of(context).textTheme.labelLarge,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                  ),
                Text(
                  members
                      .where(
                        (m) =>
                            settings['group_off']?[e.key]?.contains(m) != true,
                      )
                      .take(grid ? 5 : 10)
                      .join(' → '),
                  maxLines: grid ? 2 : 4,
                  overflow: TextOverflow.ellipsis,
                ),
              ],
            ],
          ),
          leading: savedGroups.containsKey(e.key)
              ? IconButton(
                  tooltip: disabledGroups.contains(e.key)
                      ? context.strings.enableGroup
                      : context.strings.disableGroup,
                  icon: Icon(
                    disabledGroups.contains(e.key)
                        ? CrabforgeSymbols.toggleOff
                        : CrabforgeSymbols.toggleOn,
                  ),
                  onPressed: busy || running
                      ? null
                      : () => save({
                          ...settings,
                          'disabled_groups': [
                            ...disabledGroups.where((id) => id != e.key),
                            if (!disabledGroups.contains(e.key)) e.key,
                          ],
                        }),
                )
              : const Icon(CrabforgeSymbols.accountTree),
          onTap: busy || running ? null : () => group(e.key),
          actions: [
            IconButton(
              tooltip: WidgetsLocalizations.of(context).reorderItemUp,
              onPressed: busy || running || e.key == groups.keys.first
                  ? null
                  : () => moveGroup(e.key, -1),
              icon: const Icon(CrabforgeSymbols.arrowUpward),
            ),
            IconButton(
              tooltip: WidgetsLocalizations.of(context).reorderItemDown,
              onPressed: busy || running || e.key == groups.keys.last
                  ? null
                  : () => moveGroup(e.key, 1),
              icon: const Icon(CrabforgeSymbols.arrowDownward),
            ),
            IconButton(
              tooltip: context.strings.copyGroup,
              onPressed: busy || running
                  ? null
                  : () => act(() async {
                      final previous = snapshot!;
                      final text = await api.copiedGroup(
                        configuration: previous,
                        from: e.key,
                      );
                      await persist(previous, text);
                    }),
              icon: const Icon(CrabforgeSymbols.contentCopy),
            ),
            IconButton(
              tooltip: context.strings.shareGroup,
              onPressed: busy ? null : () => act(() => shareGroup(e.key)),
              icon: const Icon(CrabforgeSymbols.share),
            ),
            IconButton(
              tooltip: context.strings.removeGroup,
              onPressed: busy || running
                  ? null
                  : () async {
                      if (await confirm(e.key) && mounted) {
                        await save({
                          ...settings,
                          'groups': {...savedGroups}..remove(e.key),
                          'group_match': {
                            ...?settings['group_match'] as JsonMap?,
                          }..remove(e.key),
                          'group_placed': {
                            ...?settings['group_placed'] as JsonMap?,
                          }..remove(e.key),
                          'disabled_groups': disabledGroups
                              .where((id) => id != e.key)
                              .toList(),
                          'group_unlists': [
                            for (final g in settings['group_unlists'] ?? [])
                              if (g != e.key) g,
                          ],
                          'group_off': {...?settings['group_off'] as JsonMap?}
                            ..remove(e.key),
                          'group_notes': {
                            ...?settings['group_notes'] as JsonMap?,
                          }..remove(e.key),
                          'group_first_content': {
                            ...?settings['group_first_content'] as JsonMap?,
                          }..remove(e.key),
                          'group_patience': {
                            ...?settings['group_patience'] as JsonMap?,
                          }..remove(e.key),
                          'group_rules': {
                            ...?settings['group_rules'] as JsonMap?,
                          }..remove(e.key),
                          'group_classifiers': {
                            ...?settings['group_classifiers'] as JsonMap?,
                          }..remove(e.key),
                          'group_labels': {
                            ...?settings['group_labels'] as JsonMap?,
                          }..remove(e.key),
                          'group_display_order': [
                            for (final name
                                in settings['group_display_order'] ?? [])
                              if (name != e.key) name,
                          ],
                          'former_groups': {
                            ...?settings['former_groups'] as JsonMap?,
                          }..removeWhere((_, v) => v == e.key),
                          'hidden_auto_groups': {
                            ...hiddenGroups,
                            if (e.key.startsWith('auto-')) e.key,
                          }.toList(),
                          'group_weights': {...groupWeights}..remove(e.key),
                          'group_quota': {
                            ...?settings['group_quota'] as JsonMap?,
                          }..remove(e.key),
                          'group_affinity': {
                            ...?settings['group_affinity'] as JsonMap?,
                          }..remove(e.key),
                          'group_context': {
                            ...?settings['group_context'] as JsonMap?,
                          }..remove(e.key),
                          'group_tiers': {
                            ...?settings['group_tiers'] as JsonMap?,
                          }..remove(e.key),
                          ...clientLimitSettings(settings, 'group/${e.key}', (
                            compact: null,
                            windows: const {},
                          )),
                          'group_last_weights': {
                            ...?settings['group_last_weights'] as JsonMap?,
                          }..remove(e.key),
                          'group_picks': {...groupPicks}..remove(e.key),
                          'group_last_picks': {
                            ...?settings['group_last_picks'] as JsonMap?,
                          }..remove(e.key),
                          'rotating_groups': rotatingGroups
                              .where((g) => g != e.key)
                              .toList(),
                        });
                      }
                    },
              icon: const Icon(CrabforgeSymbols.delete),
            ),
          ],
        );
      },
    ),
  ];
  Future<void> moveGroup(String name, int step) {
    final order = groups.keys.toList();
    final index = order.indexOf(name);
    order.removeAt(index);
    order.insert(index + step, name);
    return save({...settings, 'group_display_order': order});
  }

  Future<void> importGroup() async {
    final previous = snapshot!;
    final result = await showDialog<JsonMap>(
      context: context,
      builder: (_) => SharedGroupImport(configuration: previous),
    );
    if (!mounted || result == null) return;
    await act(() async {
      await persist(previous, jsonEncode(result['configuration']));
      if (!mounted) return;
      final report = result['report'] as JsonMap;
      final missing = List<String>.from(report['missing']);
      final instead = List<String>.from(report['instead']);
      final ref = 'group/${report['id']}';
      if (missing.isEmpty && instead.isEmpty) {
        notice(ref);
        return;
      }
      await showDialog<void>(
        context: context,
        builder: (c) => AlertDialog(
          scrollable: true,
          title: Text(ref),
          content: SelectableText(
            [
              if (missing.isNotEmpty)
                '${context.strings.missingMembers}\n${missing.join('\n')}',
              if (instead.isNotEmpty)
                '${context.strings.replacedMembers}\n${instead.join('\n')}',
            ].join('\n\n'),
          ),
          actions: [
            TextButton(
              onPressed: () => Navigator.pop(c),
              child: Text(MaterialLocalizations.of(c).closeButtonLabel),
            ),
          ],
        ),
      );
    });
  }

  List<Widget> routesPage() {
    final strings = context.strings;
    final routeProviders = {
      for (final provider in providers) provider['id'] as String: provider,
    };
    final all = routeAttempts;
    final query = routeSearch.text.trim().toLowerCase();
    final visible = query.isEmpty
        ? all
        : all.where((attempt) => attempt.matches(query)).toList();
    final selected = visible
        .where((attempt) => attempt.id == selectedAttempt)
        .firstOrNull;
    final paths = <(String?, String), RouteAttempt>{};
    final related = selected == null
        ? visible
        : all.where((attempt) => attempt.requestId == selected.requestId);
    if (selected != null) paths[(selected.agent, selected.provider)] = selected;
    for (final attempt in related) {
      final path = (attempt.agent, attempt.provider);
      paths.putIfAbsent(path, () => attempt);
      if (paths.length == 4) break;
    }
    void select(int id) =>
        setState(() => selectedAttempt = selectedAttempt == id ? null : id);
    final failedWrites = status['usage_failures'] as int? ?? 0;
    return [
      SliverList.list(
        children: [
          Align(
            alignment: AlignmentDirectional.centerEnd,
            child: TextButton.icon(
              icon: Icon(
                failedWrites == 0
                    ? CrabforgeSymbols.history
                    : CrabforgeSymbols.error,
              ),
              label: Text(
                failedWrites == 0
                    ? strings.usageHistory
                    : '${strings.usageIncomplete} ($failedWrites)',
              ),
              onPressed: () => showDialog<void>(
                context: context,
                builder: (_) => UsageHistory(failedWrites: failedWrites),
              ),
            ),
          ),
          RouteOverview(attempts: all, running: running),
          const SizedBox(height: MaterialSpacing.large),
          if (all.isEmpty)
            note(
              running ? strings.waiting : strings.historyHelp,
              CrabforgeSymbols.timeline,
            )
          else ...[
            SearchBar(
              controller: routeSearch,
              hintText: MaterialLocalizations.of(context).searchFieldLabel,
              leading: const Icon(CrabforgeSymbols.search),
              trailing: [
                if (routeSearch.text.isNotEmpty)
                  IconButton(
                    tooltip: MaterialLocalizations.of(context)
                        .clearButtonTooltip,
                    onPressed: () => setState(routeSearch.clear),
                    icon: const Icon(CrabforgeSymbols.close),
                  ),
              ],
              onChanged: (_) => setState(() {}),
            ),
            // Keep the graph mounted across searches with no matches.
            SizedBox(height: paths.isEmpty ? 16 : 18),
            RouteActivity(
              attempts: paths.values.toList(growable: false),
              arrivals: routeArrivals,
              pendingIds: routePending,
              clients: Map.fromEntries(
                agents.map((agent) => MapEntry(agent.$1, agent.$2)),
              ),
              providers: routeProviders,
              selected: selected?.id,
              onSelected: select,
            ),
            if (paths.isEmpty)
              note(strings.noMatchingAttempts, CrabforgeSymbols.searchOff)
            else ...[
              RouteUsageSummary(attempts: related),
              heading(strings.recentAttempts(visible.length)),
            ],
          ],
        ],
      ),
      CollectionSliver.builder(
        grid: grid,
        height: 128,
        itemCount: visible.length,
        itemBuilder: (context, index) {
          final attempt = visible[index];
          return CollectionTile(
            grid: grid,
            onTap: () => select(attempt.id),
            leading: attempt.providerIcon(routeProviders),
            title: collectionTitle(
              [
                attempt.model,
                ...attempt.groups,
                '${attempt.provider}/${attempt.upstream}',
                if (attempt.swapped && attempt.served != null) attempt.served!,
              ].join(' → '),
            ),
            detail: Text(
              [
                '#${attempt.requestId}',
                if (attempt.served != null &&
                    attempt.served != (attempt.sentModel ?? attempt.upstream))
                  strings.routeServedModel(attempt.served!),
                attempt.agent ?? strings.routeUnknownClient,
                ?attempt.gatewayKey,
                ?attempt.account,
                if (attempt.session case final String id)
                  strings.routeSession(id),
                attempt.outcome(context),
                strings.routeElapsed(attempt.elapsed),
                ...attempt.performance(context),
                ...attempt.details(context),
              ].join(' · '),
            ),
            actions: [
              Text(TimeOfDay.fromDateTime(attempt.time).format(context)),
            ],
          );
        },
      ),
    ];
  }

  List<Widget> gatewayPage() {
    final base = clientOrigin?.replace(path: '/v1').toString();
    final webBase = clientOrigin?.replace(path: '/v1/web').toString();
    final foreground = colors.onPrimaryContainer;
    return [
      SliverList.list(
        children: [
          Card.filled(
            color: colors.primaryContainer,
            shape: const RoundedRectangleBorder(
              borderRadius: MaterialShape.extraLarge,
            ),
            child: Padding(
              padding: const EdgeInsets.all(24),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Row(
                    children: [
                      CollectionGlyph(
                        Icon(CrabforgeSymbols.dns, fill: running ? 1 : 0),
                      ),
                      const SizedBox(width: 14),
                      Expanded(
                        child: Text(
                          running
                              ? context.strings.running
                              : context.strings.stopped,
                          style: Theme.of(context).textTheme.headlineSmall
                              ?.copyWith(
                                color: foreground,
                                fontWeight: FontWeight.w600,
                              ),
                        ),
                      ),
                    ],
                  ),
                  if (base != null) ...[
                    const SizedBox(height: 12),
                    ListTile(
                      contentPadding: EdgeInsets.zero,
                      title: Text(context.strings.apiBase),
                      subtitle: SelectableText(base),
                      textColor: foreground,
                      iconColor: foreground,
                      trailing: IconButton(
                        tooltip: context.strings.copyBase,
                        onPressed: () => copy(base, context.strings.baseCopied),
                        icon: const Icon(CrabforgeSymbols.contentCopy),
                      ),
                    ),
                  ],
                  if (webBase != null)
                    ListTile(
                      contentPadding: EdgeInsets.zero,
                      title: Text(context.strings.webApiBase),
                      subtitle: SelectableText(webBase),
                      textColor: foreground,
                      iconColor: foreground,
                      trailing: IconButton(
                        tooltip: context.strings.copyWebApiBase,
                        onPressed: () =>
                            copy(webBase, context.strings.baseCopied),
                        icon: const Icon(CrabforgeSymbols.contentCopy),
                      ),
                    ),
                  const SizedBox(height: 16),
                  Wrap(
                    spacing: 8,
                    runSpacing: 8,
                    children: [
                      FilledButton.icon(
                        onPressed: busy ? null : toggleGateway,
                        icon: Icon(
                          running
                              ? CrabforgeSymbols.stop
                              : CrabforgeSymbols.playArrow,
                        ),
                        label: Text(
                          running
                              ? context.strings.stop
                              : context.strings.start,
                        ),
                      ),
                      OutlinedButton.icon(
                        style: OutlinedButton.styleFrom(
                          foregroundColor: foreground,
                        ),
                        onPressed: busy
                            ? null
                            : () => act(() async {
                                final key = await api.gatewayKey();
                                if (mounted) {
                                  await copy(key, context.strings.keyCopied);
                                }
                              }),
                        icon: const Icon(CrabforgeSymbols.key),
                        label: Text(context.strings.copyKey),
                      ),
                      TextButton.icon(
                        style: TextButton.styleFrom(
                          foregroundColor: foreground,
                        ),
                        icon: const Icon(CrabforgeSymbols.key),
                        label: Text(context.strings.gatewayKeys),
                        onPressed: busy
                            ? null
                            : () => showDialog<void>(
                                context: context,
                                builder: (_) => GatewayKeys(
                                  routingPlugins: routingPlugins,
                                  portal: clientOrigin?.replace(path: '/me'),
                                  models: [
                                    if (savedGroups.isNotEmpty) 'group/*',
                                    for (final group in savedGroups.keys)
                                      'group/$group',
                                    for (final provider in providers) ...[
                                      '${provider['id']}/*',
                                      for (final model in availableModels(
                                        provider,
                                      ))
                                        '${provider['id']}/$model',
                                    ],
                                  ],
                                ),
                              ),
                      ),
                      TextButton.icon(
                        style: TextButton.styleFrom(
                          foregroundColor: foreground,
                        ),
                        onPressed: busy || running ? null : network,
                        icon: const Icon(CrabforgeSymbols.tune),
                        label: Text(context.strings.networkSettings),
                      ),
                    ],
                  ),
                ],
              ),
            ),
          ),
          heading('P2P · QUIC'),
        ],
      ),
      CollectionSliver(
        grid: grid,
        height: 105,
        children: [
          CollectionTile(
            grid: grid,
            leading: const Icon(CrabforgeSymbols.vpnKey),
            title: collectionTitle(context.strings.localPeer),
            detail: SelectableText('/p2p/$peerId'),
            actions: [
              IconButton(
                tooltip: context.strings.copyPeer,
                onPressed: () =>
                    copy('/p2p/$peerId', context.strings.peerCopied),
                icon: const Icon(CrabforgeSymbols.contentCopy),
              ),
            ],
          ),
          CollectionTile(
            grid: grid,
            leading: const Icon(CrabforgeSymbols.settingsEthernet),
            title: collectionTitle(context.strings.listenAddress),
            detail: SelectableText(
              status['peer'] ??
                  (settings['peer_listen'].isEmpty
                      ? context.strings.disabled
                      : settings['peer_listen']),
            ),
          ),
          CollectionTile(
            grid: grid,
            leading: const Icon(CrabforgeSymbols.groupWork),
            title: collectionTitle(context.strings.trustedPeers),
            detail: Text('${(settings['allowed_peers'] as List).length}'),
          ),
        ],
      ),
      _GatewayOptions(
        grid: grid,
        children: [
          Card.filled(
            child: ListTile(
              leading: const Icon(CrabforgeSymbols.devices),
              title: Text(context.strings.clients),
              trailing: const Icon(CrabforgeSymbols.chevronRight),
              onTap: () => navigate(5),
            ),
          ),
          gatewayTunnel(),
          Card.filled(
            child: SwitchListTile(
              secondary: const Icon(CrabforgeSymbols.lock),
              title: Text(context.strings.requestRedaction),
              subtitle: Text(
                running
                    ? context.strings.requestRedactionRunning
                    : context.strings.requestRedactionHelp,
              ),
              value: settings['redact_requests'] == true,
              onChanged: running || busy
                  ? null
                  : (enabled) => save({
                      ...settings,
                      'redact_requests': enabled,
                      if (!enabled) 'restore_redactions': false,
                    }),
            ),
          ),
          if (settings['redact_requests'] == true)
            Card.filled(
              child: SwitchListTile(
                title: Text(context.strings.restoreRedactions),
                value: settings['restore_redactions'] == true,
                onChanged: running || busy
                    ? null
                    : (enabled) =>
                          save({...settings, 'restore_redactions': enabled}),
              ),
            ),
          Card.filled(
            child: SwitchListTile(
              secondary: const Icon(CrabforgeSymbols.history),
              title: Text(context.strings.usageHistory),
              subtitle: Text(context.strings.usageHistoryHelp),
              value: settings['usage_history'] == true,
              onChanged: running || busy
                  ? null
                  : (enabled) => save({...settings, 'usage_history': enabled}),
            ),
          ),
          Card.filled(
            child: ListTile(
              leading: const Icon(CrabforgeSymbols.timeline),
              title: Text(context.strings.otelExport),
              subtitle: Text(
                (status['otel_failures'] ?? 0) > 0
                    ? '${context.strings.otelFailures} (${status['otel_failures']})'
                    : settings['otel_enabled'] == true
                    ? settings['otel_endpoint']
                    : context.strings.disabled,
                maxLines: 2,
                overflow: TextOverflow.ellipsis,
              ),
              trailing: const Icon(CrabforgeSymbols.chevronRight),
              onTap: running || busy
                  ? null
                  : () async {
                      final changes = await showDialog<JsonMap>(
                        context: context,
                        builder: (_) => OtelSettings(settings: settings),
                      );
                      if (mounted && changes != null) {
                        await save({...settings, ...changes});
                      }
                    },
            ),
          ),
        ],
      ),
      SliverToBoxAdapter(
        child: Padding(
          padding: const EdgeInsets.all(12),
          child: Text(
            'Crabforge ${status['version']}',
            style: Theme.of(context).textTheme.bodySmall,
          ),
        ),
      ),
    ];
  }

  List<Widget> agentPage() {
    final strings = context.strings;
    final root = clientOrigin
        ?.replace(pathSegments: ['agent', selectedAgent])
        .toString();
    final connection = Card.filled(
      color: colors.surfaceContainerLow,
      child: Padding(
        padding: const EdgeInsets.all(20),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            DropdownMenu<String>(
              trailingIcon: const Icon(CrabforgeSymbols.arrowDropDown),
              selectedTrailingIcon: const Icon(CrabforgeSymbols.arrowDropUp),
              label: Text(strings.clientPicker),
              expandedInsets: EdgeInsets.zero,
              enableFilter: true,
              requestFocusOnTap: true,
              menuHeight: 320,
              initialSelection: selectedAgent,
              leadingIcon: Center(
                widthFactor: 1,
                heightFactor: 1,
                child: IntegrationIcon.client(selectedAgent),
              ),
              dropdownMenuEntries: [
                for (final (id, name) in agents)
                  DropdownMenuEntry(
                    value: id,
                    label: name,
                    labelWidget: Text(name, softWrap: true),
                    leadingIcon: IntegrationIcon.client(id),
                  ),
              ],
              onSelected: (id) {
                if (id != null) setState(() => selectedAgent = id);
              },
            ),
            const SizedBox(height: 8),
            ListTile(
              contentPadding: EdgeInsets.zero,
              title: Text(strings.agentRoot),
              subtitle: root == null
                  ? Text(strings.clientAddressPending)
                  : SelectableText(root),
              trailing: IconButton(
                tooltip: strings.copyRoot,
                icon: const Icon(CrabforgeSymbols.contentCopy),
                onPressed: root == null
                    ? null
                    : () => copy(root, strings.rootCopied),
              ),
            ),
            if (root != null)
              Text(
                strings.agentHelp,
                style: Theme.of(context).textTheme.bodySmall,
              ),
          ],
        ),
      ),
    );
    final selectedActions = selectedClientActions();
    return [
      SliverToBoxAdapter(
        child: Padding(
          padding: const EdgeInsets.only(bottom: 16),
          child: clientActionGroup(strings.extensions, [
            OutlinedButton.icon(
              onPressed: quickClientSetup,
              icon: const Icon(CrabforgeSymbols.devices),
              label: Text(strings.quickClientSetup),
            ),
            OutlinedButton.icon(
              onPressed: busy ? null : longConversations,
              icon: const Icon(CrabforgeSymbols.tune),
              label: Text(strings.longConversations),
            ),
            OutlinedButton.icon(
              onPressed: () => showDialog<void>(
                context: context,
                builder: (_) => const AgentHooks(),
              ),
              icon: const Icon(CrabforgeSymbols.bolt),
              label: Text(strings.agentHooks),
            ),
            OutlinedButton.icon(
              onPressed: () => showDialog<void>(
                context: context,
                builder: (_) => const PluginBundles(),
              ),
              icon: const Icon(CrabforgeSymbols.inventory2),
              label: Text(strings.pluginBundles),
            ),
          ]),
        ),
      ),
      SliverToBoxAdapter(
        child: LayoutBuilder(
          builder: (context, bounds) {
            if (selectedActions.isEmpty) return connection;
            final tools = clientActionGroup(
              strings.clientSettings,
              selectedActions,
            );
            if (bounds.maxWidth < 740 ||
                MediaQuery.textScalerOf(context).scale(16) >= 22) {
              return Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [connection, const SizedBox(height: 12), tools],
              );
            }
            return IntrinsicHeight(
              child: Row(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  Expanded(child: connection),
                  const SizedBox(width: 16),
                  Expanded(child: tools),
                ],
              ),
            );
          },
        ),
      ),
      SliverToBoxAdapter(
        child: Padding(
          padding: const EdgeInsets.only(top: 16),
          child: clientActionGroup(strings.clientResources, [
            TextButton.icon(
              onPressed: () => showDialog<void>(
                context: context,
                builder: (_) => const MemoryLibrary(),
              ),
              icon: const Icon(CrabforgeSymbols.bookmarks),
              label: Text(context.strings.memoryLibrary),
            ),
            TextButton.icon(
              onPressed: () => showDialog<void>(
                context: context,
                builder: (_) => const AgentRules(),
              ),
              icon: const Icon(CrabforgeSymbols.rule),
              label: Text(context.strings.agentRules),
            ),
            TextButton.icon(
              onPressed: () => showDialog<void>(
                context: context,
                builder: (_) => const AgentSkills(),
              ),
              icon: const Icon(CrabforgeSymbols.extension),
              label: Text(context.strings.agentSkills),
            ),
            TextButton.icon(
              onPressed: () => showDialog<void>(
                context: context,
                builder: (_) => const AgentEnvironment(),
              ),
              icon: const Icon(CrabforgeSymbols.terminal),
              label: Text(context.strings.agentEnvironment),
            ),
            TextButton.icon(
              onPressed: () => showDialog<void>(
                context: context,
                builder: (_) => const ClaudePlugins(),
              ),
              icon: const IntegrationIcon.client('claude', size: 18),
              label: Text(context.strings.claudePlugins),
            ),
            TextButton.icon(
              onPressed: () => showDialog<void>(
                context: context,
                builder: (_) => const AgentFiles(subagents: true),
              ),
              icon: const Icon(CrabforgeSymbols.groupWork),
              label: Text(context.strings.agentSubagents),
            ),
            TextButton.icon(
              onPressed: () => showDialog<void>(
                context: context,
                builder: (_) => const AgentFiles(subagents: false),
              ),
              icon: const Icon(CrabforgeSymbols.shortcut),
              label: Text(context.strings.agentCommands),
            ),
            TextButton.icon(
              onPressed: () => showDialog<void>(
                context: context,
                builder: (_) => AgentSessions(
                  models: {
                    for (final provider in providers)
                      for (final model in availableModels(provider))
                        '${provider['id']}/$model',
                    ...catalogGroupRefs.values,
                  }.toList()..sort(),
                ),
              ),
              icon: const Icon(CrabforgeSymbols.history),
              label: Text(context.strings.agentSessions),
            ),
          ]),
        ),
      ),
      SliverToBoxAdapter(child: heading(strings.supportedClients)),
      CollectionSliver.builder(
        grid: grid,
        height: 34,
        minWidth: 270,
        itemCount: agents.length,
        itemBuilder: (tileContext, index) {
          final (id, name) = agents[index];
          final selected = selectedAgent == id;
          return Card.filled(
            color: selected
                ? colors.secondaryContainer
                : colors.surfaceContainerLow,
            shape: const RoundedRectangleBorder(
              borderRadius: MaterialShape.large,
            ),
            clipBehavior: Clip.antiAlias,
            child: ListTile(
              key: ValueKey('client-$id'),
              selected: selected,
              selectedColor: colors.onSecondaryContainer,
              horizontalTitleGap: 12,
              contentPadding: const EdgeInsets.symmetric(
                horizontal: 14,
                vertical: 6,
              ),
              leading: CollectionGlyph(
                IntegrationIcon.client(id),
                highlighted: selected,
              ),
              title: Text(name, maxLines: 1, overflow: TextOverflow.ellipsis),
              subtitle: name == id
                  ? null
                  : Text(id, maxLines: 1, overflow: TextOverflow.ellipsis),
              trailing: selected
                  ? const Icon(CrabforgeSymbols.check, size: 20)
                  : null,
              onTap: () {
                setState(() => selectedAgent = id);
                Scrollable.of(tileContext).position.jumpTo(0);
              },
            ),
          );
        },
      ),
    ];
  }

  Widget clientActionGroup(String title, List<Widget> actions) => Card.filled(
    color: colors.surfaceContainerLow,
    child: Padding(
      padding: const EdgeInsets.fromLTRB(20, 16, 20, 16),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Semantics(
            header: true,
            child: Text(title, style: Theme.of(context).textTheme.titleMedium),
          ),
          const SizedBox(height: 8),
          Wrap(spacing: 8, runSpacing: 8, children: actions),
        ],
      ),
    ),
  );

  List<Widget> selectedClientActions() => [
    if (projectAgents.contains(selectedAgent))
      OutlinedButton.icon(
        onPressed: () => showDialog<void>(
          context: context,
          barrierDismissible: false,
          builder: (_) => ProjectInstructionsEditor(agent: selectedAgent),
        ),
        icon: const Icon(CrabforgeSymbols.description),
        label: Text(context.strings.projectInstructions),
      ),
    if (projectMcpAgents.contains(selectedAgent))
      OutlinedButton.icon(
        onPressed: () => showDialog<void>(
          context: context,
          builder: (_) => ProjectMcp(agent: selectedAgent),
        ),
        icon: const Icon(CrabforgeSymbols.hub),
        label: Text(context.strings.projectMcp),
      ),
    if (supportsUserInstructions(selectedAgent))
      OutlinedButton.icon(
        onPressed: () => showDialog<void>(
          context: context,
          barrierDismissible: false,
          builder: (_) => ProjectInstructionsEditor(
            agent: selectedAgent,
            userInstructions: true,
          ),
        ),
        icon: const Icon(CrabforgeSymbols.person),
        label: Text(context.strings.agentInstructions),
      ),
    if (selectedAgent == 'omp') ...[
      OutlinedButton.icon(
        onPressed: busy ? null : () => act(() => chooseOmpProtocol(context)),
        icon: const Icon(CrabforgeSymbols.settingsEthernet),
        label: Text(context.strings.gatewayProtocol),
      ),
      OutlinedButton.icon(
        onPressed: busy ? null : () => act(() => editOmpRole(context)),
        icon: const Icon(CrabforgeSymbols.assignmentInd),
        label: Text(context.strings.roleModels),
      ),
      OutlinedButton.icon(
        onPressed: busy
            ? null
            : () => act(() async {
                final profile = await chooseOmpProfile(context);
                if (profile == null) return;
                final count = await api.syncOmpCatalog(profile: profile);
                if (mounted) {
                  notice('$profile · ${context.strings.models} ($count)');
                }
              }),
        icon: const Icon(CrabforgeSymbols.sync),
        label: Text(context.strings.syncModelCatalog),
      ),
      OutlinedButton.icon(
        onPressed: busy
            ? null
            : () => act(() => editOmpSettings(context, OmpEditor.advisor)),
        icon: const Icon(CrabforgeSymbols.settings),
        label: Text(context.strings.advisorSettings),
      ),
      OutlinedButton.icon(
        onPressed: busy
            ? null
            : () => act(() => editOmpSettings(context, OmpEditor.thinking)),
        icon: const Icon(CrabforgeSymbols.psychology),
        label: Text(context.strings.thinkingLevels),
      ),
    ],
  ];

  Widget gatewayTunnel() => Card.filled(
    child: ListTile(
      leading: Icon(
        status['tunnel'] == null
            ? CrabforgeSymbols.linkOff
            : CrabforgeSymbols.link,
      ),
      title: Text(context.strings.tunnel),
      subtitle: Text(
        status['tunnel'] == null
            ? context.strings.disconnected
            : 'http://${status['tunnel']}/v1',
      ),
      trailing: TextButton(
        onPressed: busy
            ? null
            : () async {
                if (status['tunnel'] != null) {
                  await act(() async {
                    await api.disconnectPeer();
                    final updated = await api.status();
                    if (mounted) setState(() => applyStatus(updated));
                  });
                  return;
                }
                final address = await showDialog<(String, String, String)>(
                  context: context,
                  builder: (_) => const TunnelEditor(),
                );
                if (address != null && mounted) {
                  await act(() async {
                    await api.connectPeer(
                      remote: address.$1,
                      listen: address.$2,
                      relayFallback: address.$3.isEmpty ? null : address.$3,
                    );
                    final updated = await api.status();
                    if (mounted) setState(() => applyStatus(updated));
                  });
                }
              },
        child: Text(
          status['tunnel'] == null
              ? context.strings.connect
              : context.strings.disconnect,
        ),
      ),
    ),
  );
}

// Descriptions can wrap to several lines in the desktop grid. Use the
// taller tile to size each pair without measuring the entire settings page.
class _GatewayOptions extends StatelessWidget {
  const _GatewayOptions({required this.grid, required this.children});
  final bool grid;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) => SliverLayoutBuilder(
    builder: (context, constraints) {
      final gap = grid ? 12.0 : 6.0;
      final paired =
          grid &&
          constraints.crossAxisExtent >=
              2 * (200 + MediaQuery.textScalerOf(context).scale(150)) + gap;
      return SliverPadding(
        padding: EdgeInsets.only(top: gap),
        sliver: SliverList.separated(
          itemCount: paired ? (children.length + 1) ~/ 2 : children.length,
          separatorBuilder: (_, _) => SizedBox(height: gap),
          itemBuilder: (_, row) {
            final index = paired ? row * 2 : row;
            if (!paired || index + 1 == children.length) return children[index];
            return Table(
              defaultVerticalAlignment:
                  TableCellVerticalAlignment.intrinsicHeight,
              columnWidths: {1: FixedColumnWidth(gap)},
              children: [
                TableRow(
                  children: [
                    children[index],
                    const SizedBox.shrink(),
                    children[index + 1],
                  ],
                ),
              ],
            );
          },
        ),
      );
    },
  );
}

class ModelCatalog extends StatefulWidget {
  const ModelCatalog({
    super.key,
    required this.providers,
    required this.groupRefs,
    required this.canEdit,
    required this.onEdit,
    this.onPrice,
    this.onLimit,
    required this.onGroup,
    required this.grid,
    required this.onToggle,
  });
  final List<JsonMap> providers;
  final Map<String, String> groupRefs;
  final bool canEdit;
  final bool grid;
  final VoidCallback? onToggle;
  final ValueChanged<JsonMap> onEdit;
  final ValueChanged<String>? onPrice;
  final ValueChanged<String>? onLimit;
  final ValueChanged<String> onGroup;
  @override
  State<ModelCatalog> createState() => _ModelCatalogState();
}

typedef _CatalogEntry = ({
  String id,
  String search,
  String? model,
  JsonMap? provider,
  String? group,
});

class _ModelCatalogState extends State<ModelCatalog> {
  String filter = '';
  late List<_CatalogEntry> entries;
  late List<_CatalogEntry> rows;

  @override
  void initState() {
    super.initState();
    indexModels();
  }

  @override
  void didUpdateWidget(ModelCatalog oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (!identical(oldWidget.providers, widget.providers) ||
        !identical(oldWidget.groupRefs, widget.groupRefs)) {
      indexModels();
    }
  }

  void indexModels() {
    entries = [
      for (final provider in widget.providers)
        for (final model in availableModels(provider))
          catalogEntry(
            '${provider['id']}/$model',
            model: model,
            provider: provider,
          ),
      for (final group in widget.groupRefs.entries)
        catalogEntry(group.value, group: group.key),
    ];
    filterModels();
  }

  _CatalogEntry catalogEntry(
    String id, {
    String? model,
    JsonMap? provider,
    String? group,
  }) => (
    id: id,
    search: id.toLowerCase(),
    model: model,
    provider: provider,
    group: group,
  );

  void filterModels() {
    rows = filter.isEmpty
        ? entries
        : entries.where((entry) => entry.search.contains(filter)).toList();
  }

  @override
  Widget build(BuildContext context) {
    final strings = context.strings;
    final grid = widget.grid;
    final material = MaterialLocalizations.of(context);
    return Padding(
      padding: EdgeInsets.symmetric(
        horizontal: MediaQuery.sizeOf(context).width >= workspaceWideBreakpoint
            ? 38
            : 18,
        vertical: 28,
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          WorkspaceHeader(
            title: strings.models,
            actions: [LayoutToggle(grid: grid, onPressed: widget.onToggle)],
          ),
          SearchBar(
            hintText: material.searchFieldLabel,
            leading: const Icon(CrabforgeSymbols.search),
            onChanged: (value) {
              final query = value.trim().toLowerCase();
              if (query == filter) return;
              setState(() {
                filter = query;
                filterModels();
              });
            },
          ),
          const SizedBox(height: 12),
          if (rows.isEmpty)
            _EmptyCatalog(
              widget.providers.isEmpty
                  ? strings.providerHelp
                  : strings.noModelsFound,
            ),
          Expanded(
            child: LayoutBuilder(
              builder: (context, bounds) {
                Widget item(BuildContext context, int i) {
                  final row = rows[i];
                  final group = row.group;
                  final provider = row.provider;
                  final icon = group != null
                      ? const Icon(CrabforgeSymbols.accountTree)
                      : provider == null
                      ? const Icon(CrabforgeSymbols.memory)
                      : IntegrationIcon.configuredProvider(
                          provider,
                          model: row.model,
                        );
                  final actions = [
                    if (group == null &&
                        provider?['web_site'] == null &&
                        (widget.onPrice != null || widget.onLimit != null))
                      PopupMenuButton<(String, ValueChanged<String>)>(
                        tooltip: strings.modelLimits,
                        onSelected: (action) => action.$2(action.$1),
                        itemBuilder: (_) => [
                          for (final target in {
                            row.id,
                            '${row.id.split('/').first}/*',
                          }) ...[
                            if (target != row.id) const PopupMenuDivider(),
                            PopupMenuItem(
                              enabled: false,
                              child: Text(
                                target,
                                maxLines: 2,
                                overflow: TextOverflow.ellipsis,
                              ),
                            ),
                            if (widget.onLimit case final edit?)
                              PopupMenuItem(
                                value: (target, edit),
                                child: Text(strings.modelLimits),
                              ),
                            if (widget.onPrice case final edit?)
                              PopupMenuItem(
                                value: (target, edit),
                                child: Text(strings.tokenRates),
                              ),
                          ],
                        ],
                        icon: const Icon(CrabforgeSymbols.tune),
                      ),
                    if (group != null ||
                        (provider != null && provider['web_site'] == null))
                      IconButton(
                        tooltip: group != null
                            ? strings.editGroup
                            : strings.editProvider,
                        onPressed: widget.canEdit
                            ? () => group != null
                                  ? widget.onGroup(group)
                                  : widget.onEdit(provider!)
                            : null,
                        icon: const Icon(CrabforgeSymbols.edit),
                      ),
                    IconButton(
                      tooltip: material.copyButtonLabel,
                      onPressed: () async {
                        await Clipboard.setData(ClipboardData(text: row.id));
                        if (context.mounted) {
                          ScaffoldMessenger.of(context).showSnackBar(
                            SnackBar(content: Text(strings.modelCopied)),
                          );
                        }
                      },
                      icon: const Icon(CrabforgeSymbols.contentCopy),
                    ),
                  ];
                  return CollectionTile(
                    grid: grid,
                    leading: icon,
                    title: grid
                        ? Tooltip(
                            message: row.id,
                            child: Text(
                              row.id,
                              maxLines: 2,
                              overflow: TextOverflow.ellipsis,
                            ),
                          )
                        : SelectableText(row.id),
                    actions: actions,
                  );
                }

                if (!grid) {
                  return ListView.separated(
                    key: const PageStorageKey('model-list'),
                    itemCount: rows.length,
                    itemBuilder: item,
                    separatorBuilder: (_, _) => const SizedBox(height: 6),
                  );
                }
                return GridView.builder(
                  key: const PageStorageKey('model-grid'),
                  itemCount: rows.length,
                  itemBuilder: item,
                  gridDelegate: SliverGridDelegateWithFixedCrossAxisCount(
                    crossAxisCount: (bounds.maxWidth / 240).floor().clamp(1, 4),
                    mainAxisSpacing: 12,
                    crossAxisSpacing: 12,
                    mainAxisExtent:
                        90 + MediaQuery.textScalerOf(context).scale(38),
                  ),
                );
              },
            ),
          ),
        ],
      ),
    );
  }
}

class _EmptyCatalog extends StatelessWidget {
  const _EmptyCatalog(this.message);
  final String message;

  @override
  Widget build(BuildContext context) => Card.filled(
    child: ListTile(
      leading: const Icon(CrabforgeSymbols.searchOff),
      title: Text(message),
    ),
  );
}
