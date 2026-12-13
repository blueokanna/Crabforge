import 'dart:convert';

import 'agent_sessions.dart' show sessionAgentNames;
import 'appearance.dart';
import 'backend_error.dart';

import 'package:flutter/material.dart';
import 'package:flutter/foundation.dart';

import 'integration_icon.dart';
import 'material_symbols.dart';
import 'collection_view.dart';
import 'language.dart';
import 'model_picker.dart';
import 'model_limits.dart';
import 'provider_rates.dart';
import 'provider_limits.dart';
import 'src/rust/api.dart' as api;

typedef JsonMap = Map<String, dynamic>;
typedef ProviderSelection = ({JsonMap configuration, String key});

class SharedGroupImport extends StatefulWidget {
  const SharedGroupImport({super.key, required this.configuration});
  final String configuration;

  @override
  State<SharedGroupImport> createState() => _SharedGroupImportState();
}

class _SharedGroupImportState extends State<SharedGroupImport> {
  String text = '';
  String? error;
  bool replace = false;
  bool loading = false;

  Future<void> submit() async {
    setState(() {
      loading = true;
      error = null;
    });
    try {
      final result = await api.importedGroup(
        configuration: widget.configuration,
        text: text,
        replace: replace,
      );
      if (mounted) Navigator.pop(context, jsonDecode(result) as JsonMap);
    } catch (e) {
      if (mounted) {
        setState(() {
          error = '$e';
          loading = false;
        });
      }
    }
  }

  @override
  Widget build(BuildContext context) => AlertDialog(
    scrollable: true,
    title: Text(context.strings.importGroup),
    content: SizedBox(
      width: 480,
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          TextField(
            autofocus: true,
            enabled: !loading,
            minLines: 3,
            maxLines: 8,
            decoration: InputDecoration(
              labelText: context.strings.sharedGroupText,
              errorText: error,
              errorMaxLines: 5,
            ),
            onChanged: (value) => setState(() {
              text = value;
              error = null;
            }),
          ),
          CheckboxListTile(
            contentPadding: EdgeInsets.zero,
            title: Text(context.strings.replaceGroup),
            value: replace,
            onChanged: loading
                ? null
                : (value) => setState(() => replace = value ?? false),
          ),
        ],
      ),
    ),
    actions: [
      TextButton(
        onPressed: () => Navigator.pop(context),
        child: Text(context.strings.cancel),
      ),
      FilledButton(
        onPressed: loading || text.trim().isEmpty ? null : submit,
        child: Text(context.strings.save),
      ),
    ],
  );
}

const protocolLabels = {
  'chat': 'Chat Completions',
  'responses': 'Responses',
  'anthropic': 'Anthropic Messages',
  'gemini': 'Gemini',
  'decisions': 'OpenAI Decisions',
  'systemone': 'System One',
};

class ProviderEditor extends StatefulWidget {
  const ProviderEditor({
    super.key,
    required this.presets,
    this.provider,
    this.initialPreset,
  });
  final List<JsonMap> presets;
  final JsonMap? provider;
  final JsonMap? initialPreset;
  @override
  State<ProviderEditor> createState() => _ProviderEditorState();
}

class _ProviderEditorState extends State<ProviderEditor> {
  static const planPresets = {
    'kimi-code',
    'kimi-code-cn',
    'zai-coding',
    'zhipu-coding',
  };

  Future<void> openPlanConsole() async {
    try {
      await api.openPlanConsole(preset: selectedPreset?['id'] ?? id.text);
    } catch (failure) {
      if (mounted) setState(() => discoveryMessage = backendError(failure));
    }
  }

  final form = GlobalKey<FormState>();
  final patience = GlobalKey<FormFieldState<String>>();
  bool loading = false;
  String? discoveryMessage;
  bool advanced = false;
  String protocol = 'chat';
  JsonMap? selectedPreset;
  String presetModelText = '';
  late String authHeader = widget.provider?['endpoints']?['auth_header'] ?? '';
  JsonMap? resource;
  static const expressBase =
      'https://aiplatform.googleapis.com/v1/publishers/google';
  late bool vertexPreset =
      widget.provider?['endpoints']?['vertex'] != null ||
      widget.provider?['endpoints']?['gemini'] == expressBase;
  late bool vertexProject = savedVertex != null;
  JsonMap? get savedVertex =>
      widget.provider?['endpoints']?['vertex'] as JsonMap?;
  late final project = TextEditingController(text: savedVertex?['project']);
  late final location = TextEditingController(
    text: savedVertex?['location'] ?? 'global',
  );
  late final credentials = TextEditingController(
    text: savedVertex?['credentials'],
  );
  late final impersonate = TextEditingController(
    text: savedVertex?['impersonate'],
  );
  late final vertexBase = TextEditingController(
    text: savedVertex?['base_url'] ?? savedVertex?['baseUrl'],
  );
  final resourceUrl = TextEditingController();
  JsonMap get endpoints => {
    if (vertexProject)
      'vertex': {
        'project': project.text.trim().toLowerCase(),
        'location': location.text.trim().toLowerCase(),
        'credentials': credentials.text.trim(),
        'impersonate': impersonate.text.trim(),
        'base_url': vertexBase.text.trim(),
      }
    else
      for (final e in urls.entries)
        if ((e.key != 'decisions' && e.key != 'systemone') ||
            e.value.text.trim().isNotEmpty)
          e.key: e.value.text.trim(),
    if (modelsUrl.text.trim().isNotEmpty) 'models_url': modelsUrl.text.trim(),
    if (!vertexProject &&
        urls['anthropic']!.text.trim().isNotEmpty &&
        authHeader.isNotEmpty)
      'auth_header': authHeader,
  };

  Future<void> discover() async {
    if (!(form.currentState?.validate() ?? false)) return;
    final requested = source;
    final requestedAuth = authHeader;
    final (_, remote, key, _) = requested;
    setState(() {
      loading = true;
      discoveryMessage = null;
    });
    try {
      final result = jsonDecode(
        await api.discoverModelCatalog(
          endpoints: jsonEncode(endpoints),
          keyEnv: key,
          remoteGateway: remote,
          inlineKey: requested.$4 == 0 ? null : apiKey.text.trim(),
          providerId: widget.provider?['id'],
        ),
      ) as JsonMap;
      final ids = List<String>.from(result['models']);
      if (!mounted) return;
      if (requested != source || requestedAuth != authHeader) {
        discoveryMessage = context.strings.changed;
      } else {
        models.text = {...linesOf(models.text), ...ids}.join('\n');
        freeModels = Set<String>.from(result['free_models']);
        catalogSpecs = Map<String, dynamic>.from(result['catalog_specs'] ?? {});
        modelVariants = Map<String, dynamic>.from(
          result['model_variants'] ?? {},
        );
        directory = result['model_directory'] as JsonMap?;
        authHeader = result['auth_header'] as String? ?? authHeader;
        metadataSource = source;
        modelProtocols = Map<String, dynamic>.from(
          result['model_protocols'] ?? {},
        );
        reasoningLevels = Map<String, dynamic>.from(
          result['model_reasoning_levels'] ?? {},
        );
        discoveryMessage = context.strings.modelsRead(ids.length);
      }
    } catch (e) {
      discoveryMessage = backendError(e);
    } finally {
      if (mounted) setState(() => loading = false);
    }
  }

  late final id = TextEditingController(text: widget.provider?['id']);
  final rates = GlobalKey<ProviderRatesState>();
  late Set<String> freeModels = Set<String>.from(
    widget.provider?['free_models'] ?? [],
  );
  late JsonMap catalogSpecs = Map<String, dynamic>.from(
    widget.provider?['catalog_specs'] ?? {},
  );
  late JsonMap? directory = widget.provider?['model_directory'] as JsonMap?;
  int credentialRevision = 0;
  // Track edits without storing another copy of an inline credential.
  (String, bool, String, int) get source {
    final bases = endpoints..remove('auth_header');
    if (bases.containsKey('models_url') &&
        [
          'chat',
          'responses',
          'anthropic',
          'gemini',
        ].any((key) => (bases[key] as String? ?? '').isNotEmpty)) {
      bases.remove('decisions');
      bases.remove('systemone');
    }
    return (
      jsonEncode(bases),
      remoteGateway,
      keyEnv.text.trim(),
      vertexProject || apiKey.text.trim().isEmpty ? 0 : credentialRevision,
    );
  }

  late (String, bool, String, int) metadataSource;
  late JsonMap modelVariants = Map<String, dynamic>.from(
    widget.provider?['model_variants'] ?? {},
  );
  late JsonMap modelProtocols = Map<String, dynamic>.from(
    widget.provider?['model_protocols'] ?? {},
  );
  late JsonMap reasoningLevels = Map<String, dynamic>.from(
    widget.provider?['model_reasoning_levels'] ?? {},
  );
  late final models = TextEditingController(
    text: (widget.provider?['models'] as List?)?.join('\n'),
  );
  late bool remoteGateway = widget.provider?['remote_gateway'] == true;
  late bool searches = widget.provider?['searches'] == true;
  bool get canDeclareSearch =>
      !vertexProject &&
      !remoteGateway &&
      (urls['anthropic']!.text.trim().isNotEmpty ||
          urls['responses']!.text.trim().isNotEmpty);
  late bool nativeFetch =
      (widget.provider?['native_fetch'] ?? widget.provider?['nativeFetch']) ==
      true;
  bool get supportsNativeFetch {
    if (vertexProject || remoteGateway) return false;
    final uri = Uri.tryParse(urls['anthropic']!.text.trim());
    return uri != null &&
        uri.scheme == 'https' &&
        uri.host == 'api.deepseek.com' &&
        uri.port == 443 &&
        uri.userInfo.isEmpty &&
        !uri.hasQuery &&
        !uri.hasFragment &&
        const {
          '/anthropic',
          '/anthropic/v1',
        }.contains(uri.path.replaceFirst(RegExp(r'/+$'), ''));
  }

  late final refreshEvery = TextEditingController(
    text: widget.provider?['refresh_every'],
  );
  late final autoInclude = TextEditingController(
    text: (widget.provider?['auto_include'] as List?)?.join('\n'),
  );
  late final fallback = TextEditingController(
    text: (widget.provider?['fallback'] as List?)?.join('\n'),
  );
  late bool allowFallback = widget.provider?['no_stand_in'] != true;
  late final keyEnv = TextEditingController(text: widget.provider?['key_env']);
  final apiKey = TextEditingController();
  late final catalog = TextEditingController(text: widget.provider?['catalog']);
  late final modelsUrl = TextEditingController(
    text: widget.provider?['endpoints']['models_url'],
  );
  late final urls = {
    for (final p in protocolLabels.keys)
      p: TextEditingController(text: widget.provider?['endpoints'][p]),
  };
  late bool custom = widget.provider == null && widget.initialPreset == null;

  @override
  void initState() {
    super.initState();
    metadataSource = source;
    if (widget.initialPreset case final preset?) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) select(preset);
      });
    }
  }

  @override
  void dispose() {
    for (final c in [
      id,
      models,
      refreshEvery,
      autoInclude,
      fallback,
      keyEnv,
      apiKey,
      catalog,
      modelsUrl,
      resourceUrl,
      project,
      location,
      credentials,
      impersonate,
      vertexBase,
      ...urls.values,
    ]) {
      c.dispose();
    }
    super.dispose();
  }

  void select(JsonMap? p) {
    if (p == null) return;
    freeModels.clear();
    catalogSpecs.clear();
    modelVariants.clear();
    directory = null;
    modelProtocols.clear();
    reasoningLevels.clear();
    apiKey.clear();
    id.text = p['id'];
    catalog.text = p['catalog'] ?? '';
    modelsUrl.text = p['endpoints']['models_url'] ?? '';
    final presetModels = (p['models'] as List?)?.cast<String>() ?? [];
    final usePresetModels =
        models.text.isEmpty || models.text == presetModelText;
    presetModelText = presetModels.join('\n');
    if (usePresetModels) models.text = presetModelText;
    setState(() {
      selectedPreset = p;
      custom = false;
      resource = p['resource'];
      remoteGateway = p['remote_gateway'] == true;
      searches = p['searches'] == true;
      nativeFetch = p['native_fetch'] == true;
      authHeader = p['endpoints']['auth_header'] ?? '';
      vertexPreset = p['id'] == 'google-vertex';
      vertexProject = false;
      resourceUrl.clear();
      discoveryMessage = usePresetModels && presetModels.isNotEmpty
          ? context.strings.presetLoaded
          : null;
    });
    keyEnv.text =
        resource == null &&
            (p['endpoints'].values as Iterable).every(
              (v) => v.toString().startsWith('http://localhost'),
            )
        ? ''
        : '${RegExp(r'^[0-9]').hasMatch(id.text) ? 'PROVIDER_' : ''}${id.text.toUpperCase().replaceAll(RegExp('[^A-Z0-9_]'), '_')}_API_KEY';
    for (final e in urls.entries) {
      e.value.text = p['endpoints'][e.key] ?? '';
    }
  }

  void selectCustom() {
    setState(() {
      if (models.text == presetModelText) models.clear();
      presetModelText = '';
      selectedPreset = null;
      custom = true;
      protocol = 'chat';
      resource = null;
      remoteGateway = false;
      searches = false;
      nativeFetch = false;
      authHeader = '';
      vertexPreset = false;
      vertexProject = false;
      discoveryMessage = null;
      id.clear();
      keyEnv.clear();
      apiKey.clear();
      catalog.clear();
      modelsUrl.clear();
      freeModels.clear();
      catalogSpecs.clear();
      modelProtocols.clear();
      reasoningLevels.clear();
      for (final url in urls.values) {
        url.clear();
      }
    });
  }

  @override
  Widget build(BuildContext context) => AlertDialog(
    title: Text(
      widget.provider == null
          ? context.strings.addProvider
          : context.strings.editProvider,
    ),
    content: SizedBox(
      width: 520,
      child: SingleChildScrollView(
        padding: const EdgeInsets.only(top: 10),
        child: Form(
          key: form,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              if (widget.provider == null)
                DropdownMenu<JsonMap>(
                  trailingIcon: const Icon(CrabforgeSymbols.arrowDropDown),
                  selectedTrailingIcon: const Icon(
                    CrabforgeSymbols.arrowDropUp,
                  ),
                  label: Text(context.strings.searchPresets),
                  initialSelection:
                      widget.initialPreset ?? const <String, dynamic>{},
                  leadingIcon: const Icon(CrabforgeSymbols.search),
                  expandedInsets: EdgeInsets.zero,
                  enableFilter: true,
                  requestFocusOnTap: true,
                  menuHeight: 348,
                  dropdownMenuEntries: [
                    DropdownMenuEntry(
                      value: const <String, dynamic>{},
                      label: context.strings.customProvider,
                    ),
                    for (final p in widget.presets)
                      DropdownMenuEntry(
                        value: p,
                        label: p['name'],
                        labelWidget: Text(p['name'], softWrap: true),
                        leadingIcon: IntegrationIcon.provider(
                          p['id'],
                          remote: p['remote_gateway'] == true,
                        ),
                      ),
                  ],
                  onSelected: (preset) =>
                      preset?.isEmpty == true ? selectCustom() : select(preset),
                ),
              if (widget.provider != null || selectedPreset == null || advanced)
                field(
                  context,
                  id,
                  context.strings.providerId,
                  enabled: widget.provider == null,
                  required: true,
                ),
              if (!vertexProject)
                Padding(
                  padding: const EdgeInsets.only(top: 14),
                  child: TextFormField(
                    controller: apiKey,
                    onChanged: (_) => credentialRevision++,
                    obscureText: true,
                    autocorrect: false,
                    enableSuggestions: false,
                    validator: (raw) {
                      final value = raw?.trim() ?? '';
                      return value.length > 4096 ||
                              RegExp(r'[^!-~]').hasMatch(value)
                          ? context.strings.invalidProviderApiKey
                          : null;
                    },
                    decoration: InputDecoration(
                      labelText: context.strings.providerApiKey,
                      helperText: context.strings.providerApiKeyHelp,
                      helperMaxLines: 2,
                    ),
                  ),
                ),
              if (const {
                    TargetPlatform.windows,
                    TargetPlatform.macOS,
                    TargetPlatform.linux,
                  }.contains(defaultTargetPlatform) &&
                  planPresets.contains(selectedPreset?['id'] ?? id.text))
                Align(
                  alignment: AlignmentDirectional.centerStart,
                  child: TextButton(
                    onPressed: openPlanConsole,
                    child: Text(context.strings.planConsole),
                  ),
                ),
              if (vertexPreset)
                SwitchListTile(
                  title: Text(context.strings.vertexProject),
                  value: vertexProject,
                  onChanged: (enabled) => setState(() {
                    vertexProject = enabled;
                    if (enabled && keyEnv.text == 'GOOGLE_VERTEX_API_KEY') {
                      keyEnv.clear();
                    }
                    if (!enabled) {
                      urls['gemini']!.text = expressBase;
                      if (keyEnv.text.isEmpty) {
                        keyEnv.text = 'GOOGLE_VERTEX_API_KEY';
                      }
                    }
                  }),
                ),
              if (vertexProject) ...[
                field(context, project, context.strings.cloudProjectId),
                field(
                  context,
                  location,
                  context.strings.vertexLocation,
                  hint: 'global, eu, us-central1',
                ),
                field(
                  context,
                  credentials,
                  context.strings.googleCredentials,
                  hint: 'GOOGLE_APPLICATION_CREDENTIALS',
                ),
                field(context, impersonate, context.strings.impersonateAccount),
                field(
                  context,
                  vertexBase,
                  context.strings.resourceRoot,
                  hint: 'https://aiplatform.googleapis.com',
                ),
              ],
              if (resource != null)
                Padding(
                  padding: const EdgeInsets.only(top: 14),
                  child: TextFormField(
                    controller: resourceUrl,
                    decoration: InputDecoration(
                      labelText: context.strings.resourceRoot,
                      hintText: resource!['hint'],
                    ),
                    onChanged: (raw) {
                      final base = raw.trim().replaceFirst(RegExp(r'/+$'), '');
                      for (final e in (resource!['paths'] as JsonMap).entries) {
                        urls[e.key]!.text = base.isEmpty
                            ? ''
                            : '$base${e.value}';
                      }
                    },
                  ),
                ),
              if (custom && !advanced) ...[
                Padding(
                  padding: const EdgeInsets.only(top: 14),
                  child: DropdownMenu<String>(
                    trailingIcon: const Icon(CrabforgeSymbols.arrowDropDown),
                    selectedTrailingIcon: const Icon(
                      CrabforgeSymbols.arrowDropUp,
                    ),
                    label: Text(context.strings.providerProtocol),
                    initialSelection: protocol,
                    expandedInsets: EdgeInsets.zero,
                    dropdownMenuEntries: [
                      for (final entry in protocolLabels.entries)
                        DropdownMenuEntry(value: entry.key, label: entry.value),
                    ],
                    onSelected: (value) =>
                        setState(() => protocol = value ?? 'chat'),
                  ),
                ),
                field(
                  context,
                  urls[protocol]!,
                  context.strings.protocolBase(protocolLabels[protocol]!),
                  required: true,
                ),
              ],
              field(context, models, context.strings.modelIds, lines: 3),
              Align(
                alignment: AlignmentDirectional.centerStart,
                child: TextButton.icon(
                  onPressed: loading ? null : discover,
                  icon: const Icon(CrabforgeSymbols.sync),
                  label: Text(
                    loading
                        ? context.strings.readingModels
                        : context.strings.readModels,
                  ),
                ),
              ),
              if (discoveryMessage != null)
                Padding(
                  padding: const EdgeInsets.only(bottom: 6),
                  child: Align(
                    alignment: AlignmentDirectional.centerStart,
                    child: SelectableText(discoveryMessage!),
                  ),
                ),
              SwitchListTile(
                contentPadding: EdgeInsets.zero,
                title: Text(context.strings.providerAdvanced),
                value: advanced,
                onChanged: (value) => setState(() => advanced = value),
              ),
              Visibility(
                visible: advanced,
                maintainState: true,
                child: Column(
                  children: [
                    field(
                      context,
                      keyEnv,
                      context.strings.keyEnv,
                      hint: context.strings.keyHint,
                    ),
                    ProviderRates(key: rates, provider: widget.provider),
                    field(
                      context,
                      refreshEvery,
                      context.strings.catalogRefreshInterval,
                      hint: remoteGateway ? '10m' : '10m, 6h, 1d, off',
                    ),
                    field(
                      context,
                      autoInclude,
                      context.strings.catalogAutoInclude,
                      hint: 'gpt-*\nre:claude-.*',
                      lines: 2,
                    ),
                    if (!vertexProject)
                      for (final e in urls.entries)
                        field(
                          context,
                          e.value,
                          context.strings.protocolBase(protocolLabels[e.key]!),
                        ),
                    if (!vertexProject && !remoteGateway)
                      ValueListenableBuilder<TextEditingValue>(
                        valueListenable: urls['anthropic']!,
                        builder: (context, url, _) => url.text.trim().isEmpty
                            ? const SizedBox.shrink()
                            : Padding(
                                padding: const EdgeInsets.only(top: 14),
                                child: DropdownMenu<String>(
                                  trailingIcon: const Icon(
                                    CrabforgeSymbols.arrowDropDown,
                                  ),
                                  selectedTrailingIcon: const Icon(
                                    CrabforgeSymbols.arrowDropUp,
                                  ),
                                  key: ValueKey(authHeader),
                                  label: Text(
                                    context.strings.anthropicAuthHeader,
                                  ),
                                  initialSelection: authHeader,
                                  expandedInsets: EdgeInsets.zero,
                                  dropdownMenuEntries: [
                                    DropdownMenuEntry(
                                      value: '',
                                      label:
                                          context.strings.automaticAuthHeader,
                                    ),
                                    const DropdownMenuEntry(
                                      value: 'x-api-key',
                                      label: 'x-api-key',
                                    ),
                                    const DropdownMenuEntry(
                                      value: 'bearer',
                                      label: 'Authorization: Bearer',
                                    ),
                                  ],
                                  onSelected: (value) {
                                    if (value != null) {
                                      setState(() => authHeader = value);
                                    }
                                  },
                                ),
                              ),
                      ),
                    if (!vertexProject && !remoteGateway)
                      ListenableBuilder(
                        listenable: Listenable.merge([
                          urls['anthropic'],
                          urls['responses'],
                        ]),
                        builder: (context, _) => canDeclareSearch
                            ? SwitchListTile(
                                key: const ValueKey('provider-searches'),
                                contentPadding: EdgeInsets.zero,
                                title: Text(context.strings.providerSearches),
                                value: searches,
                                onChanged: (value) =>
                                    setState(() => searches = value),
                              )
                            : const SizedBox.shrink(),
                      ),
                    if (!vertexProject && !remoteGateway)
                      ValueListenableBuilder<TextEditingValue>(
                        valueListenable: urls['anthropic']!,
                        builder: (context, _, _) => supportsNativeFetch
                            ? SwitchListTile(
                                contentPadding: EdgeInsets.zero,
                                title: Text(
                                  context.strings.deepseekNativeFetch,
                                ),
                                value: nativeFetch,
                                onChanged: (value) =>
                                    setState(() => nativeFetch = value),
                              )
                            : const SizedBox.shrink(),
                      ),
                    field(
                      context,
                      modelsUrl,
                      context.strings.catalogUrl,
                      hint: context.strings.catalogHint,
                    ),
                    field(
                      context,
                      catalog,
                      context.strings.providerCatalogs,
                      hint: 'kimi-code-plan-global, vercel',
                    ),
                    field(
                      context,
                      fallback,
                      context.strings.providerFallback,
                      hint: 'provider/model\ngroup/backup',
                      lines: 2,
                    ),
                    _SecondsField(
                      fieldKey: patience,
                      seconds: widget.provider?['patience'] ?? -1,
                      label: context.strings.groupPatienceSeconds,
                      invalid: context.strings.invalidGroupPatience,
                      maximum: 240,
                      hint: context.strings.defaultGroupPatienceHelp,
                    ),
                    SwitchListTile(
                      title: Text(context.strings.allowProviderFallback),
                      value: allowFallback,
                      onChanged: (value) =>
                          setState(() => allowFallback = value),
                    ),
                  ],
                ),
              ),
            ],
          ),
        ),
      ),
    ),
    actions: [
      TextButton(
        onPressed: () => Navigator.pop(context),
        child: Text(context.strings.cancel),
      ),
      FilledButton(
        onPressed: () {
          if (form.currentState!.validate()) {
            final wait =
                int.tryParse(patience.currentState?.value?.trim() ?? '') ?? -1;
            final selected = linesOf(models.text);
            final current = metadataSource == source;
            final metadata = <String>{
              ...selected,
              if (current)
                if (directory?['available'] case final List available)
                  ...available.cast<String>(),
            };
            final variants = <String, dynamic>{
              if (current && !remoteGateway && !vertexProject)
                for (final id in metadata)
                  if (modelVariants.containsKey(id)) id: modelVariants[id],
            };
            final members = <String>{
              for (final id in selected)
                if (variants[id]?['ids'] case final List ids)
                  ...ids.cast<String>(),
            };
            metadata.addAll(members);
            final names =
                widget.provider?['upstream_names'] ??
                widget.provider?['upstreamNames'];
            final wireNames = <String, dynamic>{
              if (names is JsonMap &&
                  (vertexProject ||
                      [
                        'chat',
                        'responses',
                        'anthropic',
                      ].any((id) => urls[id]!.text.trim().isNotEmpty)))
                for (final id in ['*', ...selected, ...members])
                  if (names.containsKey(id)) id: names[id],
            };
            Navigator.pop(context, (
              key: vertexProject ? '' : apiKey.text.trim(),
              configuration: <String, dynamic>{
                'id': id.text.trim(),
                'key_env': keyEnv.text.trim(),
                ...?rates.currentState?.settings,
                for (final field in providerLimitFields)
                  if (widget.provider?[field] case final Object setting)
                    if (field != 'account_concurrency' ||
                        keyEnv.text.trim().isNotEmpty)
                      field: setting,
                if (catalog.text.trim().isNotEmpty)
                  'catalog': catalog.text.trim(),
                'models': selected,
                if (widget.provider?['model_ids'] ??
                        widget.provider?['modelIDs']
                    case final JsonMap ids)
                  'model_ids': ids,
                if (widget.provider?['former_models'] case final JsonMap former)
                  'former_models': former,
                if (widget.provider?['model_apis'] ??
                        widget.provider?['modelAPIs']
                    case final JsonMap apis)
                  'model_apis': apis,
                if (widget.provider?['fast_offered'] case final List offers)
                  'fast_offered': offers,
                if (wireNames.isNotEmpty) 'upstream_names': wireNames,
                if (variants.isNotEmpty) 'model_variants': variants,
                if (refreshEvery.text.trim().isNotEmpty)
                  'refresh_every': refreshEvery.text.trim(),
                if (autoInclude.text.trim().isNotEmpty)
                  'auto_include': linesOf(autoInclude.text),
                if (remoteGateway) 'remote_gateway': true,
                if (searches && canDeclareSearch) 'searches': true,
                if (nativeFetch && supportsNativeFetch) 'native_fetch': true,
                if (current && directory != null) 'model_directory': directory,
                if (fallback.text.trim().isNotEmpty)
                  'fallback': linesOf(fallback.text),
                if (wait != -1) 'patience': wait,
                if (!allowFallback) 'no_stand_in': true,
                if (current && catalogSpecs.isNotEmpty)
                  'catalog_specs': {
                    for (final id in metadata)
                      if (catalogSpecs.containsKey(id)) id: catalogSpecs[id],
                  },
                if (current && modelProtocols.isNotEmpty)
                  'model_protocols': {
                    for (final id in metadata)
                      if (modelProtocols.containsKey(id))
                        id: modelProtocols[id],
                  },
                if (current && reasoningLevels.isNotEmpty)
                  'model_reasoning_levels': {
                    for (final id in metadata)
                      if (reasoningLevels.containsKey(id))
                        id: reasoningLevels[id],
                  },
                if (widget.provider?['contexts'] case final JsonMap contexts)
                  'contexts': contexts,
                if (widget.provider?['outputs'] case final JsonMap outputs)
                  'outputs': outputs,
                if (current && freeModels.isNotEmpty)
                  'free_models': metadata.where(freeModels.contains).toList(),
                'endpoints': endpoints,
              },
            ));
          } else if (!advanced) {
            setState(() => advanced = true);
          }
        },
        child: Text(context.strings.save),
      ),
    ],
  );
}

Widget field(
  BuildContext context,
  TextEditingController c,
  String label, {
  String? hint,
  int lines = 1,
  bool required = false,
  bool enabled = true,
}) => Padding(
  padding: const EdgeInsets.only(top: 14),
  child: TextFormField(
    controller: c,
    minLines: lines,
    maxLines: lines == 1 ? 1 : 6,
    enabled: enabled,
    decoration: InputDecoration(labelText: label, hintText: hint),
    validator: (s) => required && (s == null || s.trim().isEmpty)
        ? context.strings.requiredField
        : null,
  ),
);

List<String> linesOf(String text) =>
    text.split('\n').map((s) => s.trim()).where((s) => s.isNotEmpty).toList();

@immutable
final class GroupStrategy {
  const GroupStrategy(this.wire);
  final String wire;

  @override
  bool operator ==(Object other) =>
      other is GroupStrategy && wire == other.wire;

  @override
  int get hashCode => wire.hashCode;

  static const order = GroupStrategy('order');
  static const rotate = GroupStrategy('rotate');
  static const weight = GroupStrategy('weight');
  static const manual = GroupStrategy('manual');
  static const smart = GroupStrategy('smart');
  static const small = GroupStrategy('small');
  static const values = [
    order,
    rotate,
    weight,
    manual,
    smart,
    GroupStrategy('usage'),
    GroupStrategy('pace'),
    GroupStrategy('drain'),
    GroupStrategy('pace-drain'),
    GroupStrategy('cheap'),
    GroupStrategy('free'),
    GroupStrategy('expiring'),
    GroupStrategy('free-cheap'),
    small,
    GroupStrategy('fast'),
  ];

  bool get usesQuota => !const [order, rotate, weight, manual].contains(this);

  String label(BuildContext context) => switch (wire) {
    'order' => context.strings.listedOrder,
    'rotate' => context.strings.rotateMembers,
    'weight' => context.strings.weightedOrder,
    'manual' => context.strings.manualRouting,
    'smart' => context.strings.quotaSoonest,
    'usage' => context.strings.quotaLeastUsed,
    'pace' => context.strings.quotaPace,
    'drain' => context.strings.quotaDrain,
    'pace-drain' => context.strings.quotaPaceDrain,
    'cheap' => context.strings.routeCheap,
    'free' => context.strings.routeFree,
    'expiring' => context.strings.routeExpiring,
    'free-cheap' => context.strings.routeFreeCheap,
    'small' => context.strings.routeSmall,
    'fast' => context.strings.routeFast,
    _ => wire,
  };
}

typedef GroupSelection = ({
  String name,
  Object? window,
  ClientLimits clients,
  String note,
  int firstContent,
  int patience,
  JsonMap routingRules,
  bool listMembers,
  List<String> off,
  List<String> members,
  List<String> patterns,
  List<String> placed,
  GroupStrategy strategy,
  String affinity,
  JsonMap tiers,
  Map<String, int> weights,
  String? pick,
});

class GroupEditor extends StatefulWidget {
  const GroupEditor({
    super.key,
    this.followsTemplate = false,
    this.agents = const [],
    required this.choices,
    required this.configuration,
    required this.patterns,
    required this.placed,
    required this.members,
    required this.strategy,
    this.routingPlugins = const [],
    this.matchModels = api.matchGroupModels,
    this.affinity = '',
    this.tiers = const {},
    this.window,
    required this.weights,
    required this.off,
    required this.listMembers,
    required this.firstContent,
    required this.patience,
    required this.routingRules,
    this.pick,
    this.name,
    this.note,
  });
  final String? name, note;
  final bool followsTemplate;
  final List<(String, String)> agents;
  final bool listMembers;
  final int firstContent;
  final int patience;
  final JsonMap routingRules;
  final GroupStrategy strategy;
  final List<String> routingPlugins;
  final Future<List<String>> Function({
    required String configuration,
    required List<String> patterns,
  })
  matchModels;
  final String affinity;
  final JsonMap tiers;
  final Object? window;
  final Map<String, int> weights;
  final String? pick;
  final String configuration;
  final List<String> choices, members, off, patterns, placed;
  @override
  State<GroupEditor> createState() => _GroupEditorState();
}

class _GroupEditorState extends State<GroupEditor> {
  late final clients = ClientLimitDraft(
    jsonDecode(widget.configuration),
    'group/${widget.name ?? ''}',
  );
  late final name = TextEditingController(text: widget.name);
  late final note = TextEditingController(text: widget.note);
  final firstContent = GlobalKey<FormFieldState<String>>();
  final patience = GlobalKey<FormFieldState<String>>();
  final routingRules = GlobalKey<FormFieldState<String>>();
  late bool listMembers = widget.listMembers;
  late String affinity = widget.affinity;
  late String speed = widget.tiers['speed'] ?? 'usual';
  late final memberTiers = <String, String>{
    for (final e in (widget.tiers['members'] as JsonMap? ?? {}).entries)
      e.key: e.value ?? 'usual',
  };
  late String windowMode = switch (widget.window) {
    null || 'largest' => 'largest',
    'smallest' => 'smallest',
    _ => 'fixed',
  };
  late String fixedWindow = switch (widget.window) {
    null || 'largest' || 'smallest' => '',
    final value => value.toString(),
  };
  late final named = [...widget.members];
  late final patterns = TextEditingController(text: widget.patterns.join('\n'));
  late List<String> placed = [...widget.placed];
  List<String> matched = [];
  bool matching = false;
  String? patternError;
  int revision = 0;

  @override
  void initState() {
    super.initState();
    patterns.addListener(preview);
    if (widget.patterns.isNotEmpty) preview();
  }

  Future<void> preview() async {
    final rules = linesOf(patterns.text);
    final current = ++revision;
    setState(() {
      matching = rules.isNotEmpty;
      patternError = null;
      matched = [];
    });
    if (rules.isEmpty) return;
    try {
      final ids = await widget.matchModels(
        configuration: widget.configuration,
        patterns: rules,
      );
      if (mounted && current == revision) {
        setState(() {
          matched = ids;
          matching = false;
        });
      }
    } catch (e) {
      if (mounted && current == revision) {
        setState(() {
          patternError = '$e';
          matching = false;
        });
      }
    }
  }

  late final off = widget.off.toSet();
  late GroupStrategy strategy = widget.strategy;
  late final weights = {...widget.weights};
  final weightInputs = <String, TextEditingController>{};
  late String? pick = widget.pick;
  @override
  void dispose() {
    name.dispose();
    note.dispose();
    patterns.dispose();
    for (final input in weightInputs.values) {
      input.dispose();
    }
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final memberSet = {...named, ...matched};
    final remaining = {...memberSet};
    final members = [...placed.where(remaining.remove), ...remaining];
    final selected = memberSet.contains(pick) ? pick : members.firstOrNull;
    final rules = linesOf(patterns.text);
    final grid = CollectionLayout.of(context).grid;
    return AlertDialog(
      title: EditorHeading(
        widget.name == null
            ? context.strings.createGroup
            : context.strings.editGroup,
      ),
      content: SizedBox(
        width: grid ? 660 : 480,
        child: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              if (widget.followsTemplate) Text(context.strings.templateHelp),
              field(context, name, context.strings.groupId),
              field(context, note, context.strings.groupNote),
              const SizedBox(height: 14),
              DropdownButtonFormField<String>(
                icon: const Icon(CrabforgeSymbols.arrowDropDown),
                initialValue: windowMode,
                isExpanded: true,
                decoration: InputDecoration(
                  labelText: context.strings.contextWindow,
                ),
                items: [
                  for (final choice in {
                    'largest': context.strings.largestWindow,
                    'smallest': context.strings.smallestWindow,
                    'fixed': context.strings.fixedWindow,
                  }.entries)
                    DropdownMenuItem(
                      value: choice.key,
                      child: Text(
                        choice.value,
                        overflow: TextOverflow.ellipsis,
                      ),
                    ),
                ],
                onChanged: (v) => setState(() => windowMode = v!),
              ),
              if (windowMode == 'fixed')
                Padding(
                  padding: const EdgeInsets.only(top: 14),
                  child: TextFormField(
                    initialValue: fixedWindow,
                    decoration: InputDecoration(
                      labelText: context.strings.fixedWindow,
                      hintText: '200k',
                      errorMaxLines: 3,
                      errorText:
                          fixedWindow.isNotEmpty &&
                              tokenLimit(fixedWindow) == null
                          ? context.strings.invalidLimit
                          : null,
                    ),
                    onChanged: (v) => setState(() => fixedWindow = v),
                  ),
                ),
              ClientLimitFields(
                draft: clients,
                agents: widget.agents,
                onChanged: () => setState(() {}),
              ),
              _SecondsField(
                fieldKey: firstContent,
                seconds: widget.firstContent,
                label: context.strings.firstContentSeconds,
                invalid: context.strings.invalidFirstContent,
                maximum: 2147483647,
                hint: context.strings.groupFirstContentHelp,
              ),
              _SecondsField(
                fieldKey: patience,
                seconds: widget.patience,
                label: context.strings.groupPatienceSeconds,
                invalid: context.strings.invalidGroupPatience,
                maximum: 240,
                hint: context.strings.groupPatienceHelp,
              ),
              Padding(
                padding: const EdgeInsets.only(top: 14),
                child: TextField(
                  controller: patterns,
                  minLines: 1,
                  maxLines: 4,
                  decoration: InputDecoration(
                    labelText: context.strings.memberPatterns,
                    hintText: 'free:workbuddy/*',
                    errorText: patternError,
                  ),
                ),
              ),
              SwitchListTile(
                contentPadding: EdgeInsets.zero,
                title: Text(context.strings.listGroupModels),
                value: listMembers,
                onChanged: (value) => setState(() => listMembers = value),
              ),
              const SizedBox(height: 14),
              DropdownButtonFormField<GroupStrategy>(
                key: const ValueKey('group-strategy'),
                isExpanded: true,
                borderRadius: MaterialShape.large,
                icon: const Icon(CrabforgeSymbols.arrowDropDown),
                decoration: InputDecoration(
                  labelText: context.strings.routingStrategy,
                ),
                initialValue: strategy,
                items: [
                  for (final mode in <GroupStrategy>{
                    ...GroupStrategy.values,
                    ...widget.routingPlugins.map(GroupStrategy.new),
                    widget.strategy,
                  })
                    DropdownMenuItem(
                      value: mode,
                      child: Text(
                        mode.label(context),
                        overflow: TextOverflow.ellipsis,
                      ),
                    ),
                ],
                onChanged: (v) {
                  if (v != null) setState(() => strategy = v);
                },
              ),
              const SizedBox(height: 14),
              DropdownButtonFormField<String>(
                icon: const Icon(CrabforgeSymbols.arrowDropDown),
                isExpanded: true,
                initialValue: affinity,
                decoration: InputDecoration(
                  labelText: context.strings.accountAffinity,
                ),
                items: [
                  for (final entry in {
                    '': context.strings.affinityDefault,
                    'off': context.strings.localAgentWebOff,
                    'turn': context.strings.affinityTurn,
                    'auto': context.strings.thinkingAuto,
                    'session': context.strings.accountSession,
                    'strict': context.strings.affinityStrict,
                  }.entries)
                    DropdownMenuItem(
                      value: entry.key,
                      child: Text(entry.value, overflow: TextOverflow.ellipsis),
                    ),
                ],
                onChanged: (v) => setState(() => affinity = v!),
              ),
              TierField(
                value: speed,
                onChanged: (v) => setState(() => speed = v),
              ),
              TierOverrides(
                values: memberTiers,
                members: members.where(
                  (m) => !m.startsWith('group/') && !m.startsWith('auto/'),
                ),
                memberLimit: (id) async {
                  final JsonMap info = jsonDecode(
                    await api.modelSettings(
                      configuration: widget.configuration,
                      id: id,
                    ),
                  );
                  return info['active_tier_limit'];
                },
                onChanged: (member, tier) => setState(() {
                  if (tier == 'inherit') {
                    memberTiers.remove(member);
                  } else {
                    memberTiers[member] = tier;
                  }
                }),
              ),
              Padding(
                padding: const EdgeInsets.only(top: 14),
                child: TextFormField(
                  key: routingRules,
                  initialValue: const JsonEncoder.withIndent('  ').convert(
                    widget.routingRules.length == 1
                        ? widget.routingRules['rules']
                        : widget.routingRules,
                  ),
                  minLines: 1,
                  maxLines: 8,
                  autocorrect: false,
                  enableSuggestions: false,
                  decoration: InputDecoration(
                    labelText: context.strings.groupRoutingRules,
                  ),
                  validator: (value) => readRoutingRules(value) == null
                      ? context.strings.invalidGroupRoutingRules
                      : null,
                ),
              ),
              const SizedBox(height: 16),
              EditorCollection(
                count: members.length,
                embedded: true,
                columnWidth: 236,
                tileHeight: strategy == GroupStrategy.weight ? 200 : 128,
                itemBuilder: (context, index) {
                  final m = members[index];
                  return CollectionTile(
                    key: ValueKey(m),
                    grid: grid,
                    title: Text(
                      m,
                      maxLines: grid ? 2 : null,
                      overflow: grid ? TextOverflow.ellipsis : null,
                    ),
                    detail: strategy != GroupStrategy.weight
                        ? null
                        : TextFormField(
                            controller: weightInputs.putIfAbsent(
                              m,
                              () => TextEditingController(
                                text: (weights[m] ?? 1).toString(),
                              ),
                            ),
                            keyboardType: TextInputType.number,
                            decoration: InputDecoration(
                              labelText: context.strings.memberWeight,
                            ),
                            autovalidateMode:
                                AutovalidateMode.onUserInteraction,
                            validator: (text) => validWeight(text)
                                ? null
                                : context.strings.invalidWeight,
                            onChanged: (text) => setState(
                              () => weights[m] = validWeight(text)
                                  ? int.parse(text)
                                  : 0,
                            ),
                          ),
                    leading: strategy == GroupStrategy.manual
                        ? IconButton(
                            isSelected: selected == m,
                            tooltip: context.strings.selectMember,
                            icon: const Icon(
                              CrabforgeSymbols.radioButtonUnchecked,
                            ),
                            selectedIcon: const Icon(
                              CrabforgeSymbols.radioButtonChecked,
                            ),
                            onPressed: () => setState(() => pick = m),
                          )
                        : Text('${index + 1}'),
                    actions: [
                      if (strategy != GroupStrategy.manual)
                        IconButton(
                          tooltip: off.contains(m)
                              ? context.strings.enableMember
                              : context.strings.disableMember,
                          icon: Icon(
                            off.contains(m)
                                ? CrabforgeSymbols.toggleOff
                                : CrabforgeSymbols.toggleOn,
                          ),
                          onPressed: () => setState(() {
                            if (!off.remove(m)) off.add(m);
                          }),
                        ),
                      IconButton(
                        tooltip: context.strings.raisePriority,
                        onPressed: members.first == m
                            ? null
                            : () {
                                setState(() {
                                  final reordered = [...members]
                                    ..removeAt(index)
                                    ..insert(index - 1, m);
                                  if (rules.isNotEmpty) {
                                    placed = reordered;
                                  } else {
                                    named
                                      ..clear()
                                      ..addAll(reordered);
                                    placed = [];
                                  }
                                });
                              },
                        icon: const Icon(CrabforgeSymbols.arrowUpward),
                      ),
                      IconButton(
                        tooltip: context.strings.removeMember,
                        onPressed: !named.contains(m)
                            ? null
                            : () => setState(() {
                                named.remove(m);
                                off.remove(m);
                              }),
                        icon: const Icon(CrabforgeSymbols.removeCircle),
                      ),
                    ],
                  );
                },
              ),
              ModelPickerField(
                label: context.strings.addCandidate,
                models: widget.choices.where((id) => !memberSet.contains(id)),
                onSelected: (id) => setState(() => named.add(id)),
              ),
            ],
          ),
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: Text(context.strings.cancel),
        ),
        FilledButton(
          onPressed:
              matching ||
                  (windowMode == 'fixed' && tokenLimit(fixedWindow) == null) ||
                  !clients.valid ||
                  patternError != null ||
                  (members.isEmpty && rules.isEmpty) ||
                  (rules.isEmpty &&
                      strategy != GroupStrategy.manual &&
                      members.every(off.contains)) ||
                  (strategy == GroupStrategy.weight &&
                      members.any((m) => weights[m] == 0))
              ? null
              : () {
                  final field = firstContent.currentState!;
                  final wait = patience.currentState!;
                  final routing = routingRules.currentState!;
                  if (!field.validate() ||
                      !wait.validate() ||
                      !routing.validate()) {
                    return;
                  }
                  // A directory refresh can temporarily hide a pattern match.
                  // Retain its preference until the rules or explicit members change.
                  final keepMatches =
                      rules.isNotEmpty && listEquals(rules, widget.patterns);
                  final explicit = widget.members.toSet();
                  final overrides = <String, String?>{
                    for (final entry in memberTiers.entries)
                      if (memberSet.contains(entry.key) ||
                          keepMatches && !explicit.contains(entry.key))
                        entry.key: entry.value == 'usual' ? null : entry.value,
                  };
                  Navigator.pop<GroupSelection>(context, (
                    name: name.text.trim(),
                    clients: clients.value,
                    window: switch (windowMode) {
                      'smallest' => 'smallest',
                      'fixed' => tokenLimit(fixedWindow),
                      _ => null,
                    },
                    note: note.text,
                    firstContent: int.parse(field.value!.trim()),
                    patience: int.parse(wait.value!.trim()),
                    routingRules: readRoutingRules(routing.value)!,
                    listMembers: listMembers,
                    off: members.where(off.contains).toList(),
                    members: members.where(named.contains).toList(),
                    patterns: rules,
                    placed: rules.isEmpty ? [] : placed,
                    strategy: strategy,
                    affinity: affinity,
                    tiers: {
                      if (speed != 'usual') 'speed': speed,
                      if (overrides.isNotEmpty) 'members': overrides,
                    },
                    pick:
                        strategy == GroupStrategy.manual ||
                            memberSet.contains(pick)
                        ? selected
                        : null,
                    weights: {for (final m in members) m: weights[m] ?? 1},
                  ));
                },
          child: Text(context.strings.save),
        ),
      ],
    );
  }

  bool validWeight(String? text) {
    final value = int.tryParse(text ?? '');
    return value != null && value > 0 && value <= 1000;
  }

  JsonMap? readRoutingRules(String? text) {
    final source = text?.trim() ?? '';
    if (source.isEmpty) return {...widget.routingRules, 'rules': []};
    try {
      final value = jsonDecode(source);
      final definition = value is List
          ? {...widget.routingRules, 'rules': value}
          : value is JsonMap
          ? value
          : null;
      final rules = definition?['rules'];
      return rules is List && rules.every((rule) => rule is JsonMap)
          ? definition
          : null;
    } on FormatException {
      return null;
    }
  }
}

class _SecondsField extends StatelessWidget {
  const _SecondsField({
    required this.fieldKey,
    required this.seconds,
    required this.label,
    required this.invalid,
    required this.maximum,
    required this.hint,
    this.minimum = -1,
  });

  final GlobalKey<FormFieldState<String>> fieldKey;
  final int seconds, minimum, maximum;
  final String label, invalid, hint;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.only(top: 14),
    child: TextFormField(
      key: fieldKey,
      initialValue: '$seconds',
      keyboardType: const TextInputType.numberWithOptions(signed: true),
      autovalidateMode: AutovalidateMode.onUserInteraction,
      decoration: InputDecoration(
        labelText: label,
        helperText: hint,
        helperMaxLines: 3,
      ),
      validator: (text) {
        final value = int.tryParse(text?.trim() ?? '', radix: 10);
        return value == null || value < minimum || value > maximum
            ? invalid
            : null;
      },
    ),
  );
}

class NetworkEditor extends StatefulWidget {
  const NetworkEditor({
    super.key,
    required this.config,
    this.models = const [],
    this.searchProviders = const [],
    this.imageModels = const [],
    this.videoModels = const [],
  });
  final JsonMap config;
  final List<String> models;
  final List<String> searchProviders;
  final List<String> imageModels;
  final List<String> videoModels;
  @override
  State<NetworkEditor> createState() => _NetworkEditorState();
}

class TunnelEditor extends StatefulWidget {
  const TunnelEditor({super.key});
  @override
  State<TunnelEditor> createState() => _TunnelEditorState();
}

class _TunnelEditorState extends State<TunnelEditor> {
  final remote = TextEditingController(),
      relay = TextEditingController(),
      local = TextEditingController(text: '127.0.0.1:3426');
  @override
  void dispose() {
    remote.dispose();
    relay.dispose();
    local.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => AlertDialog(
    title: Text(context.strings.connectRemote),
    content: SizedBox(
      width: 480,
      child: SingleChildScrollView(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            field(context, remote, context.strings.remoteQuic),
            field(context, relay, context.strings.relayFallback),
            field(context, local, context.strings.localTunnel),
            Padding(
              padding: const EdgeInsets.only(top: 16),
              child: Text(context.strings.tunnelHelp),
            ),
          ],
        ),
      ),
    ),
    actions: [
      TextButton(
        onPressed: () => Navigator.pop(context),
        child: Text(context.strings.cancel),
      ),
      FilledButton(
        onPressed: () => Navigator.pop(context, (
          remote.text.trim(),
          local.text.trim(),
          relay.text.trim(),
        )),
        child: Text(context.strings.connect),
      ),
    ],
  );
}

const _searchApis = [
  'brave',
  'tavily',
  'exa',
  'firecrawl',
  'you',
  'deepseek',
  'ollama',
  'volcengine',
  'wsa',
  'tinyfish',
  'jina',
  'contextdev',
  'searxng',
];

class _SearchApiPlan extends StatelessWidget {
  const _SearchApiPlan(
    this.value,
    this.onChanged,
    this.settings,
    this.onSettings,
  );

  final String value;
  final ValueChanged<String> onChanged;
  final JsonMap settings;
  final void Function(String, JsonMap) onSettings;

  @override
  Widget build(BuildContext context) {
    final stages = value
        .split(',')
        .map((stage) => stage.split('+').map((api) => api.trim()).toList())
        .toList();
    final active = stages.expand((stage) => stage).toSet();
    final available = _searchApis.where((api) => !active.contains(api));
    // Reorder services without changing the number of parallel slots per stage.
    // The settings are keyed by service name and move with the service.
    void move(String api, int to) {
      final ordered = active.toList();
      final from = ordered.indexOf(api);
      if (from < 0 || from == to) return;
      ordered.insert(to, ordered.removeAt(from));
      var index = 0;
      onChanged(
        stages
            .map((stage) => stage.map((_) => ordered[index++]).join('+'))
            .join(','),
      );
    }

    JsonMap options(String api) => settings[api] as JsonMap? ?? const {};
    bool enabled(String api) => options(api)['disabled'] != true;
    Widget keyChoice(String api) {
      final strings = context.strings;
      final pick = options(api)['pick'] == 'order' ? 'order' : 'rotate';
      return PopupMenuButton<String>(
        key: ValueKey('search-pick-$api'),
        tooltip: '$api · ${strings.mcpKeySelection}',
        initialValue: pick,
        onSelected: (value) =>
            onSettings(api, {...options(api), 'pick': value}),
        itemBuilder: (_) => [
          PopupMenuItem(value: 'rotate', child: Text(strings.mcpRotateKeys)),
          PopupMenuItem(value: 'order', child: Text(strings.mcpOrderedKeys)),
        ],
        child: Padding(
          padding: const EdgeInsets.symmetric(vertical: 10, horizontal: 4),
          child: Text(
            pick == 'order' ? strings.mcpOrderedKeys : strings.mcpRotateKeys,
            style: Theme.of(context).textTheme.labelMedium
                ?.copyWith(color: Theme.of(context).colorScheme.primary),
          ),
        ),
      );
    }

    void remove(String api) {
      onChanged(
        stages
            .map((stage) => stage.where((id) => id != api).join('+'))
            .where((s) => s.isNotEmpty)
            .join(','),
      );
    }

    Widget service(String api) {
      final label = enabled(api) ? api : '$api · ${context.strings.disabled}';
      Widget chip({bool highlighted = false}) => InputChip(
        key: ValueKey('search-toggle-$api'),
        label: Text(label),
        selected: enabled(api),
        onSelected: (on) => onSettings(api, {...options(api), 'disabled': !on}),
        onDeleted: active.length > 1 ? () => remove(api) : null,
        side: highlighted
            ? BorderSide(color: Theme.of(context).colorScheme.primary, width: 2)
            : null,
      );
      if (active.length == 1) return chip();
      return DragTarget<String>(
        key: ValueKey('search-drop-$api'),
        onWillAcceptWithDetails: (details) =>
            details.data != api && active.contains(details.data),
        onAcceptWithDetails: (details) =>
            move(details.data, active.toList().indexOf(api)),
        builder: (context, candidates, _) {
          final child = chip(highlighted: candidates.isNotEmpty);
          final feedback = Material(
            type: MaterialType.transparency,
            child: Chip(label: Text(label)),
          );
          if (defaultTargetPlatform == TargetPlatform.android ||
              defaultTargetPlatform == TargetPlatform.iOS) {
            return LongPressDraggable<String>(
              data: api,
              feedback: feedback,
              maxSimultaneousDrags: 1,
              child: child,
            );
          }
          return Draggable<String>(
            data: api,
            feedback: feedback,
            maxSimultaneousDrags: 1,
            child: child,
          );
        },
      );
    }

    Widget add(String separator, String label) => PopupMenuButton<String>(
      key: ValueKey('search-add-$separator'),
      tooltip: label,
      onSelected: (api) => onChanged('$value$separator$api'),
      itemBuilder: (_) => [
        for (final api in available)
          PopupMenuItem(value: api, child: Text(api)),
      ],
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 12),
        child: Text(
          label,
          style: TextStyle(color: Theme.of(context).colorScheme.primary),
        ),
      ),
    );
    return Padding(
      padding: const EdgeInsets.only(top: 8),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          for (var i = 0; i < stages.length; i++)
            Wrap(
              spacing: 6,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                if (stages.length > 1) Text('${i + 1}.'),
                for (final api in stages[i]) service(api),
              ],
            ),
          if (available.isNotEmpty)
            Wrap(
              children: [
                add('+', context.strings.mcpMergeSearch),
                add(',', context.strings.mcpFallbackSearch),
              ],
            ),
          for (final (index, api) in active.indexed) ...[
            if (api == 'searxng') const SelectableText('CRABFORGE_SEARXNG_URL'),
            Wrap(
              spacing: 8,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                SelectableText(
                  'CRABFORGE_${api.toUpperCase()}_API_KEY${const ['you', 'contextdev', 'searxng'].contains(api) ? ' (${context.strings.mcpOptionalKey})' : ''}',
                  style: Theme.of(context).textTheme.bodySmall,
                ),
                keyChoice(api),
                if (index > 0)
                  IconButton(
                    key: ValueKey('search-raise-$api'),
                    tooltip: context.strings.raisePriority,
                    visualDensity: VisualDensity.compact,
                    iconSize: 18,
                    onPressed: () => move(api, index - 1),
                    icon: const Icon(CrabforgeSymbols.arrowUpward),
                  ),
              ],
            ),
          ],
        ],
      ),
    );
  }
}

class _SearchAlternatives extends StatelessWidget {
  const _SearchAlternatives({
    required this.primary,
    required this.models,
    required this.providers,
    required this.entries,
    required this.onChanged,
  });

  final String primary;
  final List<String> models, providers, entries;
  final ValueChanged<List<String>> onChanged;

  @override
  Widget build(BuildContext context) {
    final strings = context.strings;
    final used = {primary, ...entries};
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        const SizedBox(height: 8),
        Text(
          strings.searchFallbackHelp,
          style: Theme.of(context).textTheme.bodySmall,
        ),
        for (final (index, id) in entries.indexed)
          Row(
            key: ValueKey('search-alternative-$id'),
            children: [
              Text('${index + 1}. '),
              Expanded(
                child: Tooltip(
                  message: id,
                  child: Text(
                    id.startsWith('provider:')
                        ? '${id.substring(9)} · ${strings.thinkingAuto}'
                        : id,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                  ),
                ),
              ),
              if (index > 0)
                IconButton(
                  tooltip: strings.raisePriority,
                  onPressed: () {
                    final next = entries.toList();
                    next.insert(index - 1, next.removeAt(index));
                    onChanged(next);
                  },
                  icon: const Icon(CrabforgeSymbols.arrowUpward),
                ),
              IconButton(
                tooltip: strings.remove,
                onPressed: () => onChanged(entries.toList()..removeAt(index)),
                icon: const Icon(CrabforgeSymbols.close),
              ),
            ],
          ),
        if (entries.length < 8) ...[
          const SizedBox(height: 8),
          ModelPickerField(
            key: const ValueKey('search-add-alternative'),
            label: strings.mcpFallbackSearch,
            models: models.where(
              (id) => id.contains('/') && !used.contains(id),
            ),
            automaticProviders: providers
                .where((id) => !used.contains('provider:$id'))
                .toList(growable: false),
            onSelected: (id) => onChanged([...entries, id]),
          ),
        ],
      ],
    );
  }
}

class _NetworkEditorState extends State<NetworkEditor> {
  final firstContent = GlobalKey<FormFieldState<String>>();
  final patience = GlobalKey<FormFieldState<String>>();
  final classifyTimeout = GlobalKey<FormFieldState<String>>();
  late final origins = TextEditingController(
    text: (widget.config['cors_origins'] as List? ?? []).join('\n'),
  );
  late final listen = TextEditingController(text: widget.config['listen']);
  late bool shareLan = widget.config['share_lan'] == true;
  late bool mcpRouter = widget.config['mcp_router'] == true;
  late bool onDemand = widget.config['mcp_all_tools'] != true;
  late bool visionEnabled = widget.config['vision'] != 'off';
  late bool generationEnabled = widget.config['image_gen'] != 'off';
  late bool videoEnabled = widget.config['video_gen'] != 'off';
  late bool searchEnabled = widget.config['web_search'] != 'off';
  late bool searchAll = widget.config['search_all'] == true;
  late String searchModel = switch (widget.config['web_search']) {
    'off' || 'auto' || null => '',
    final String id
        when widget.searchProviders.contains(id) && !_searchApis.contains(id) =>
      'provider:$id',
    final String id => id,
    _ => '',
  };
  late int searchCount = widget.config['search_count'] as int? ?? 6;
  late String additionalApis =
      widget.config['search_api_plan'] as String? ?? '';
  late bool apiFirst = widget.config['search_first'] == 'api';
  late List<String> alternatives = [
    for (final id
        in (widget.config['searcher_then'] as List? ?? const []).cast<String>())
      if (id.contains('/') || id.startsWith('provider:'))
        id
      else
        'provider:$id',
  ];
  bool get apiPlan =>
      !searchModel.contains('/') &&
      _searchApis.contains(searchModel.split(RegExp('[+,]')).first.trim());
  late final JsonMap searchApis = {
    ...?widget.config['search_apis'] as JsonMap?,
  };

  void updateSearchApi(String api, JsonMap options) => setState(() {
    if (options['disabled'] == true || options['pick'] == 'order') {
      searchApis[api] = options;
    } else {
      searchApis.remove(api);
    }
  });
  late String visionModel = initialModel('vision');
  late String imageModel = initialModel('image_gen');
  late String videoModel = initialModel('video_gen');
  String initialModel(String field) => switch (widget.config[field]) {
    'off' || 'auto' || null => '',
    final String id => id,
    _ => '',
  };
  late final sessionAgents =
      (widget.config['mcp_session_agents'] as List? ?? const [])
          .cast<String>()
          .toSet();
  late final allowedIps = TextEditingController(
    text: (widget.config['allowed_ips'] as List? ?? []).join('\n'),
  );
  late final peer = TextEditingController(text: widget.config['peer_listen']);
  late final allowed = TextEditingController(
    text: (widget.config['allowed_peers'] as List).join('\n'),
  );
  @override
  void dispose() {
    listen.dispose();
    allowedIps.dispose();
    peer.dispose();
    allowed.dispose();
    origins.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => AlertDialog(
    title: Text(context.strings.networkSettings),
    content: SizedBox(
      width: 500,
      child: SingleChildScrollView(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            field(context, listen, context.strings.loopback),
            SwitchListTile(
              contentPadding: EdgeInsets.zero,
              title: Text(context.strings.mcpLibrary),
              subtitle: Text(context.strings.mcpRouterHelp),
              value: mcpRouter,
              onChanged: (value) => setState(() => mcpRouter = value),
            ),
            if (mcpRouter)
              SwitchListTile(
                contentPadding: EdgeInsets.zero,
                title: Text(context.strings.mcpOnDemand),
                value: onDemand,
                onChanged: (value) => setState(() => onDemand = value),
              ),
            SwitchListTile(
              contentPadding: EdgeInsets.zero,
              title: Text(context.strings.mcpWebSearch),
              subtitle: Text(context.strings.mcpWebSearchHelp),
              value: searchEnabled,
              onChanged: (value) => setState(() => searchEnabled = value),
            ),
            if (searchEnabled) ...[
              ModelPickerField(
                key: const ValueKey('mcp-web-search'),
                label: context.strings.mcpWebSearch,
                models: _searchApis.followedBy(widget.models),
                automaticProviders: widget.searchProviders,
                value: searchModel,
                noneLabel: context.strings.thinkingAuto,
                onSelected: (value) => setState(() {
                  searchModel = value;
                  alternatives.remove(value);
                }),
              ),
              if (!apiPlan && searchModel.isNotEmpty)
                _SearchAlternatives(
                  primary: searchModel,
                  models: widget.models,
                  providers: widget.searchProviders,
                  entries: alternatives,
                  onChanged: (value) => setState(() => alternatives = value),
                ),
              if (!apiPlan) ...[
                const SizedBox(height: 12),
                ModelPickerField(
                  key: const ValueKey('search-api-plan'),
                  label: context.strings.searchApiPlan,
                  models: _searchApis,
                  value: additionalApis,
                  noneLabel: context.strings.disabled,
                  onSelected: (value) => setState(() => additionalApis = value),
                ),
                if (additionalApis.isNotEmpty)
                  SwitchListTile(
                    key: const ValueKey('search-api-first'),
                    contentPadding: EdgeInsets.zero,
                    title: Text(context.strings.searchApiFirst),
                    subtitle: Text(context.strings.searchApiOrderHelp),
                    value: apiFirst,
                    onChanged: (value) => setState(() => apiFirst = value),
                  ),
              ],
              if (apiPlan || additionalApis.isNotEmpty)
                _SearchApiPlan(
                  apiPlan ? searchModel : additionalApis,
                  (value) => setState(() {
                    if (apiPlan) {
                      searchModel = value;
                    } else {
                      additionalApis = value;
                    }
                  }),
                  searchApis,
                  updateSearchApi,
                ),
              const SizedBox(height: 12),
              DropdownButtonFormField<int>(
                icon: const Icon(CrabforgeSymbols.arrowDropDown),
                initialValue: searchCount,
                decoration: InputDecoration(
                  labelText: context.strings.mcpSearchCount,
                ),
                items: [
                  for (var i = 1; i <= 20; i++)
                    DropdownMenuItem(value: i, child: Text('$i')),
                ],
                onChanged: (value) {
                  if (value != null) searchCount = value;
                },
              ),
              SwitchListTile(
                key: const ValueKey('search-all'),
                contentPadding: EdgeInsets.zero,
                title: Text(context.strings.managedSearch),
                subtitle: Text(context.strings.managedSearchHelp),
                value: searchAll,
                onChanged: (value) => setState(() => searchAll = value),
              ),
              const SizedBox(height: 12),
            ],
            if (mcpRouter) ...[
              SwitchListTile(
                contentPadding: EdgeInsets.zero,
                title: Text(context.strings.mcpVision),
                value: visionEnabled,
                onChanged: (value) => setState(() => visionEnabled = value),
              ),
              if (visionEnabled) ...[
                ModelPickerField(
                  key: const ValueKey('mcp-vision'),
                  label: context.strings.roleModelId,
                  models: widget.models,
                  value: visionModel,
                  noneLabel: context.strings.thinkingAuto,
                  onSelected: (value) => setState(() => visionModel = value),
                ),
                const SizedBox(height: MaterialSpacing.medium),
              ],
              SwitchListTile(
                key: const ValueKey('mcp-generation'),
                contentPadding: EdgeInsets.zero,
                title: Text(context.strings.mcpGeneration),
                value: generationEnabled,
                onChanged: (value) => setState(() => generationEnabled = value),
              ),
              if (generationEnabled) ...[
                ModelPickerField(
                  key: const ValueKey('mcp-image-model'),
                  label: context.strings.mcpImageModel,
                  models: widget.imageModels,
                  value: imageModel,
                  noneLabel: context.strings.thinkingAuto,
                  onSelected: (value) => setState(() => imageModel = value),
                ),
                SwitchListTile(
                  key: const ValueKey('mcp-video'),
                  contentPadding: EdgeInsets.zero,
                  title: Text(context.strings.mcpVideo),
                  value: videoEnabled,
                  onChanged: (value) => setState(() => videoEnabled = value),
                ),
                if (videoEnabled)
                  ModelPickerField(
                    key: const ValueKey('mcp-video-model'),
                    label: context.strings.mcpVideoModel,
                    models: widget.videoModels,
                    value: videoModel,
                    noneLabel: context.strings.thinkingAuto,
                    onSelected: (value) => setState(() => videoModel = value),
                  ),
                const SizedBox(height: MaterialSpacing.medium),
              ],
              Align(
                alignment: AlignmentDirectional.centerStart,
                child: Text(
                  context.strings.mcpSessionAgents,
                  style: Theme.of(context).textTheme.bodyMedium,
                ),
              ),
              const SizedBox(height: 6),
              Align(
                alignment: AlignmentDirectional.centerStart,
                child: Wrap(
                  spacing: 8,
                  runSpacing: 4,
                  children: [
                    for (final agent in sessionAgentNames.entries)
                      FilterChip(
                        label: Text(agent.value),
                        selected: sessionAgents.contains(agent.key),
                        onSelected: (on) => setState(() {
                          if (on) {
                            sessionAgents.add(agent.key);
                          } else {
                            sessionAgents.remove(agent.key);
                          }
                        }),
                      ),
                  ],
                ),
              ),
            ],
            SwitchListTile(
              contentPadding: EdgeInsets.zero,
              title: Text(context.strings.shareLan),
              subtitle: Text(context.strings.shareLanHelp),
              value: shareLan,
              onChanged: (value) => setState(() => shareLan = value),
            ),
            if (shareLan)
              field(
                context,
                allowedIps,
                context.strings.allowedIps,
                hint: '192.168.1.0/24',
                lines: 3,
              ),
            field(
              context,
              peer,
              context.strings.peerListen,
              hint: '/ip4/0.0.0.0/udp/3427/quic-v1',
            ),
            field(context, allowed, context.strings.allowedPeers, lines: 3),
            field(
              context,
              origins,
              context.strings.browserOrigins,
              hint: 'https://app.example.com',
              lines: 3,
            ),
            _SecondsField(
              fieldKey: firstContent,
              seconds: widget.config['default_group_first_content'] ?? 0,
              label: context.strings.firstContentSeconds,
              invalid: context.strings.invalidFirstContent,
              maximum: 2147483647,
              hint: context.strings.defaultFirstContentHelp,
            ),
            _SecondsField(
              fieldKey: patience,
              seconds: widget.config['default_group_patience'] ?? -1,
              label: context.strings.groupPatienceSeconds,
              invalid: context.strings.invalidGroupPatience,
              maximum: 240,
              hint: context.strings.defaultGroupPatienceHelp,
            ),
            _SecondsField(
              fieldKey: classifyTimeout,
              seconds: widget.config['classify_timeout'] ?? 0,
              label: context.strings.classifyTimeoutSeconds,
              invalid: context.strings.classifyTimeoutHelp,
              minimum: 0,
              maximum: 60,
              hint: context.strings.classifyTimeoutHelp,
            ),
          ],
        ),
      ),
    ),
    actions: [
      TextButton(
        onPressed: () => Navigator.pop(context),
        child: Text(context.strings.cancel),
      ),
      FilledButton(
        onPressed: () {
          final field = firstContent.currentState!;
          final wait = patience.currentState!;
          final classify = classifyTimeout.currentState!;
          if (!field.validate() || !wait.validate() || !classify.validate()) {
            return;
          }
          Navigator.pop(context, <String, dynamic>{
            'listen': listen.text.trim(),
            'share_lan': shareLan,
            'mcp_router': mcpRouter,
            'mcp_all_tools': !onDemand,
            'vision': visionEnabled ? visionModel : 'off',
            'image_gen': generationEnabled ? imageModel : 'off',
            'video_gen': videoEnabled ? videoModel : 'off',
            'web_search': searchEnabled ? searchModel : 'off',
            'search_all': searchAll,
            'searcher_then': alternatives,
            'search_api_plan': additionalApis,
            'search_first': apiFirst ? 'api' : 'provider',
            'search_count': searchCount,
            'search_apis': searchApis,
            'mcp_session_agents': sessionAgents.toList()..sort(),
            'allowed_ips': linesOf(allowedIps.text),
            'peer_listen': peer.text.trim(),
            'allowed_peers': linesOf(allowed.text),
            'cors_origins': linesOf(origins.text),
            'default_group_first_content': int.parse(field.value!.trim()),
            'default_group_patience': int.parse(wait.value!.trim()),
            'classify_timeout': int.parse(classify.value!.trim()),
          });
        },
        child: Text(context.strings.save),
      ),
    ],
  );
}
