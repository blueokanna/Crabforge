import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import 'material_symbols.dart';
import 'appearance.dart';
import 'collection_view.dart';
import 'language.dart';
import 'library_query.dart';
import 'memory.dart';
import 'memory_tidy.dart';
import 'model_picker.dart';
import 'src/rust/api.dart' as api;

const sessionAgentNames = {
  'claude': 'Claude Code',
  'codex': 'Codex',
  'grok': 'Grok Build',
  'omp': 'Oh My Pi',
  'pi': 'Pi',
};

Future<void> _reviewCandidates(BuildContext context) => showDialog<void>(
  context: context,
  builder: (_) => const MemoryLibrary(initialStatus: 'candidate'),
);

class AgentSessions extends StatefulWidget {
  const AgentSessions({super.key, required this.models});

  final List<String> models;

  @override
  State<AgentSessions> createState() => _AgentSessionsState();
}

class _AgentSessionsState extends State<AgentSessions> {
  String agent = '';
  final scans = LibraryQuery();
  late Future<Map<String, dynamic>> query = fetch();

  Future<Map<String, dynamic>> fetch() =>
      scans.load(() => api.agentSessions(agent: agent.isEmpty ? null : agent));

  @override
  void dispose() {
    scans.dispose();
    super.dispose();
  }

  void refresh() {
    final result = fetch();
    setState(() {
      query = result;
    });
  }

  Future<void> details(Map<String, dynamic> session) async {
    final id = session['id'] as String;
    final locale = MaterialLocalizations.of(context);
    final strings = context.strings;
    final time = DateTime.parse(session['modified'] as String).toLocal();
    final propose = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        scrollable: true,
        title: Text(sessionAgentNames[session['agent']]!),
        content: SizedBox(
          width: 540,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            mainAxisSize: MainAxisSize.min,
            children: [
              SelectableText(session['title'] as String),
              const SizedBox(height: 12),
              Text(strings.sessionWorkingFolder),
              SelectableText(session['cwd'] as String),
              const SizedBox(height: 8),
              Text(strings.sessionProfileFolder),
              SelectableText(session['profile'] as String),
              const SizedBox(height: 8),
              SelectableText(id),
              Text(
                '${locale.formatMediumDate(time)} · '
                '${locale.formatTimeOfDay(TimeOfDay.fromDateTime(time))}',
              ),
            ],
          ),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context),
            child: Text(locale.closeButtonLabel),
          ),
          TextButton.icon(
            onPressed: () async {
              await Clipboard.setData(ClipboardData(text: id));
              if (context.mounted) Navigator.pop(context);
            },
            icon: const Icon(CrabforgeSymbols.contentCopy),
            label: Text(context.strings.copySessionId),
          ),
          TextButton(
            onPressed: widget.models.isEmpty
                ? null
                : () => Navigator.pop(context, true),
            child: Text(strings.distillTitle),
          ),
        ],
      ),
    );
    if (propose != true || !mounted) return;
    final saved = await showDialog<bool>(
      context: context,
      barrierDismissible: false,
      builder: (_) =>
          _SessionMemoryPreview(session: session, models: widget.models),
    );
    if (saved != true || !mounted) return;
    await _reviewCandidates(context);
  }

  @override
  Widget build(BuildContext context) {
    final strings = context.strings;
    return Dialog(
      child: SizedBox(
        width: 780,
        height: 620,
        child: Padding(
          padding: const EdgeInsets.all(20),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              DefaultTextStyle(
                style: Theme.of(context).textTheme.titleLarge!,
                child: EditorHeading(strings.agentSessions),
              ),
              Row(
                children: [
                  Expanded(
                    child: DropdownButton<String>(
                      borderRadius: MaterialShape.large,
                      icon: const Icon(CrabforgeSymbols.arrowDropDown),
                      value: agent,
                      isExpanded: true,
                      items: [
                        DropdownMenuItem(
                          value: '',
                          child: Text(strings.allAgents),
                        ),
                        for (final entry in sessionAgentNames.entries)
                          DropdownMenuItem(
                            value: entry.key,
                            child: Text(entry.value),
                          ),
                      ],
                      onChanged: (value) {
                        if (value == null || value == agent) return;
                        agent = value;
                        refresh();
                      },
                    ),
                  ),
                  IconButton(
                    onPressed: refresh,
                    icon: const Icon(CrabforgeSymbols.refresh),
                    tooltip: strings.reload,
                  ),
                ],
              ),
              Expanded(
                child: FutureBuilder<Map<String, dynamic>>(
                  future: query,
                  builder: (context, snapshot) {
                    if (snapshot.connectionState != ConnectionState.done) {
                      return const Center(child: CircularProgressIndicator());
                    }
                    if (snapshot.hasError) {
                      return SingleChildScrollView(
                        child: SelectableText('${snapshot.error}'),
                      );
                    }
                    final result = snapshot.requireData;
                    final sessions = (result['sessions'] as List)
                        .cast<Map<String, dynamic>>();
                    final unreadable = result['unreadable'] as int;
                    return Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        if (unreadable > 0)
                          Text(strings.unreadableSessions(unreadable)),
                        Expanded(
                          child: sessions.isEmpty
                              ? Center(child: Text(strings.noAgentSessions))
                              : EditorCollection(
                                  count: sessions.length,
                                  itemBuilder: (context, index) {
                                    final session = sessions[index];
                                    final name =
                                        sessionAgentNames[session['agent']];
                                    final status = session['archived'] == true
                                        ? ' · ${strings.memoryState('archived')}'
                                        : '';
                                    return Card.outlined(
                                      clipBehavior: Clip.hardEdge,
                                      child: ListTile(
                                        title: Text(
                                          session['title'] as String,
                                          maxLines: 2,
                                          overflow: TextOverflow.ellipsis,
                                        ),
                                        subtitle: Text('$name$status'),
                                        onTap: () => details(session),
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
              Wrap(
                alignment: WrapAlignment.end,
                spacing: 8,
                children: [
                  TextButton(
                    onPressed: () => showDialog<void>(
                      context: context,
                      builder: (_) =>
                          _DistillationSettings(models: widget.models),
                    ),
                    child: Text(strings.automaticDistillation),
                  ),
                  TextButton(
                    onPressed: () => showDialog<void>(
                      context: context,
                      builder: (_) => MemoryTidySettings(models: widget.models),
                    ),
                    child: Text(strings.memoryTidy),
                  ),
                  TextButton(
                    onPressed: () => Navigator.pop(context),
                    child: Text(
                      MaterialLocalizations.of(context).closeButtonLabel,
                    ),
                  ),
                ],
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _DistillationSettings extends StatefulWidget {
  const _DistillationSettings({required this.models});

  final List<String> models;

  @override
  State<_DistillationSettings> createState() => _DistillationSettingsState();
}

class _DistillationSettingsState extends State<_DistillationSettings> {
  bool busy = true;
  bool loaded = false;
  bool enabled = false;
  String? model;
  int days = 7;
  Map<String, dynamic>? saved;
  Map<String, dynamic>? report;
  String? error;

  @override
  void initState() {
    super.initState();
    load();
  }

  Future<void> perform(
    Future<String> Function() action, {
    bool run = false,
  }) async {
    setState(() {
      busy = true;
      error = null;
    });
    try {
      final result = await decodeLibraryResult(await action());
      if (!mounted) return;
      setState(() {
        if (run) {
          report = result;
        } else {
          saved = result['options'] as Map<String, dynamic>?;
          report = result['last'] as Map<String, dynamic>?;
          enabled = saved != null;
          model = saved?['model'] as String?;
          days = saved?['days'] as int? ?? 7;
          loaded = true;
        }
      });
    } catch (e) {
      if (mounted) setState(() => error = '$e');
    } finally {
      if (mounted) setState(() => busy = false);
    }
  }

  Future<void> load() => perform(api.memoryDistillationStatus);

  @override
  Widget build(BuildContext context) {
    final strings = context.strings;
    final locale = MaterialLocalizations.of(context);
    final models = widget.models.followedBy([
      if (saved?['model'] case String id) id,
    ]);
    final dirty =
        enabled != (saved != null) ||
        (enabled && (model != saved?['model'] || days != saved?['days']));
    final last = report;
    return AlertDialog(
      title: Text(strings.automaticDistillation),
      scrollable: true,
      content: SizedBox(
        width: 480,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          mainAxisSize: MainAxisSize.min,
          children: [
            Text(strings.automaticDistillationHelp),
            if (busy) const LinearProgressIndicator(),
            if (loaded) ...[
              SwitchListTile(
                contentPadding: EdgeInsets.zero,
                title: Text(
                  enabled ? strings.distillationEnabled : strings.disabled,
                ),
                value: enabled,
                onChanged: busy
                    ? null
                    : (value) => setState(() => enabled = value),
              ),
              if (enabled) ...[
                ModelPickerField(
                  label: strings.models,
                  value: model,
                  models: models,
                  onSelected: busy
                      ? null
                      : (value) => setState(() => model = value),
                ),
                const SizedBox(height: 12),
                DropdownButtonFormField<int>(
                  borderRadius: MaterialShape.large,
                  key: ValueKey<int?>(saved?['days'] as int?),
                  icon: const Icon(CrabforgeSymbols.arrowDropDown),
                  initialValue: days,
                  isExpanded: true,
                  decoration: InputDecoration(
                    labelText: strings.distillationLookback,
                  ),
                  items: [
                    for (final value in [7, 30, 90, 365, -1])
                      DropdownMenuItem(
                        value: value,
                        child: Text(
                          value < 0
                              ? strings.allSessions
                              : locale.formatDecimal(value),
                        ),
                      ),
                  ],
                  onChanged: busy
                      ? null
                      : (value) => setState(() => days = value!),
                ),
              ],
              if (last != null) ...[
                const SizedBox(height: 12),
                _DistillationReport(report: last, busy: busy),
              ],
            ],
            if (error != null) SelectableText(error!),
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: Text(locale.closeButtonLabel),
        ),
        if (!loaded && error != null)
          TextButton(
            onPressed: busy ? null : load,
            child: Text(strings.reload),
          ),
        if (enabled && saved != null)
          TextButton(
            onPressed: busy || dirty
                ? null
                : () => perform(api.runMemoryDistillation, run: true),
            child: Text(strings.distillationRun),
          ),
        FilledButton(
          onPressed: !loaded || busy || !dirty || (enabled && model == null)
              ? null
              : () => perform(
                  () => api.configureMemoryDistillation(
                    model: enabled ? model : null,
                    days: days,
                  ),
                ),
          child: Text(strings.save),
        ),
      ],
    );
  }
}

class _DistillationReport extends StatelessWidget {
  const _DistillationReport({required this.report, required this.busy});

  final LibraryResult report;
  final bool busy;

  @override
  Widget build(BuildContext context) {
    final strings = context.strings;
    final local = MaterialLocalizations.of(context);
    final theme = Theme.of(context);
    final started = report['started'] as int;
    final time = started.abs() <= 8640000000000
        ? DateTime.fromMillisecondsSinceEpoch(started * 1000)
        : null;
    return Card.filled(
      margin: EdgeInsets.zero,
      child: Padding(
        padding: const EdgeInsets.fromLTRB(16, 14, 16, 6),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            if (time != null) ...[
              Text(
                strings.distillationStarted(
                  local.formatShortDate(time),
                  local.formatTimeOfDay(TimeOfDay.fromDateTime(time)),
                ),
                style: theme.textTheme.titleSmall,
              ),
              const SizedBox(height: 4),
            ],
            Text(
              strings.distillationSummary(
                local.formatDecimal(report['attempted'] as int),
                local.formatDecimal(report['read'] as int),
                local.formatDecimal(report['proposed'] as int),
              ),
            ),
            if (report['unreadable'] case final int count when count > 0)
              Text(strings.unreadableSessions(count)),
            if (report['error'] case final String error)
              SelectableText(
                error,
                style: TextStyle(color: theme.colorScheme.error),
              ),
            TextButton(
              onPressed: busy ? null : () => _reviewCandidates(context),
              child: Text(strings.reviewMemoryCandidates),
            ),
          ],
        ),
      ),
    );
  }
}

class _SessionMemoryPreview extends StatefulWidget {
  const _SessionMemoryPreview({required this.session, required this.models});

  final Map<String, dynamic> session;
  final List<String> models;

  @override
  State<_SessionMemoryPreview> createState() => _SessionMemoryPreviewState();
}

class _SessionMemoryPreviewState extends State<_SessionMemoryPreview> {
  late final agent = widget.session['agent'] as String;
  late final profile = widget.session['profile'] as String;
  late final session = widget.session['id'] as String;
  late Future<Map<String, dynamic>> preview = load();
  String? model;
  String? error;
  bool busy = false;
  bool empty = false;

  Future<Map<String, dynamic>> load() async => decodeLibraryResult(
    await api.previewSessionMemory(
      agent: agent,
      profile: profile,
      session: session,
    ),
  );

  Future<void> send(String revision) async {
    setState(() {
      busy = true;
      empty = false;
      error = null;
    });
    try {
      final result = jsonDecode(
        await api.proposeSessionMemory(
          agent: agent,
          profile: profile,
          session: session,
          model: model!,
          revision: revision,
        ),
      ) as List;
      if (!mounted) return;
      if (result.isNotEmpty) {
        Navigator.pop(context, true);
      } else {
        setState(() => empty = true);
      }
    } catch (e) {
      if (mounted) setState(() => error = '$e');
    } finally {
      if (mounted) setState(() => busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final strings = context.strings;
    return PopScope(
      canPop: !busy,
      child: FutureBuilder<Map<String, dynamic>>(
        future: preview,
        builder: (context, snapshot) {
          final ready =
              snapshot.connectionState == ConnectionState.done &&
              snapshot.hasData;
          return AlertDialog(
            title: Text(strings.distillTitle),
            scrollable: true,
            content: SizedBox(
              width: 560,
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                mainAxisSize: MainAxisSize.min,
                children: [
                  if (snapshot.connectionState != ConnectionState.done || busy)
                    const LinearProgressIndicator(),
                  if (ready) ...[
                    Text(strings.distillPreview),
                    const SizedBox(height: 12),
                    ModelPickerField(
                      label: strings.models,
                      value: model,
                      models: widget.models,
                      onSelected: busy
                          ? null
                          : (value) => setState(() => model = value),
                    ),
                    const SizedBox(height: 12),
                    SelectableText(
                      (snapshot.requireData['messages'] as List).join('\n\n'),
                    ),
                  ],
                  if (snapshot.hasError || error != null)
                    SelectableText(error ?? '${snapshot.error}'),
                  if (empty) Text(strings.distillEmpty),
                ],
              ),
            ),
            actions: [
              TextButton(
                onPressed: busy ? null : () => Navigator.pop(context),
                child: Text(strings.cancel),
              ),
              if (error != null || snapshot.hasError)
                TextButton(
                  onPressed: busy
                      ? null
                      : () => setState(() {
                          preview = load();
                          model = null;
                          error = null;
                        }),
                  child: Text(strings.reload),
                ),
              FilledButton(
                onPressed: ready && !busy && model != null
                    ? () => send(snapshot.requireData['revision'] as String)
                    : null,
                child: Text(strings.distillSend),
              ),
            ],
          );
        },
      ),
    );
  }
}
