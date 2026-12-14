import 'dart:async';
import 'dart:convert';

import 'package:file_selector/file_selector.dart';
import 'package:flutter/material.dart';

import 'agent_review.dart';
import 'language.dart';
import 'material_symbols.dart';
import 'model_picker.dart';
import 'src/rust/api.dart' as api;
import 'workspace_motion.dart';

class LocalAgent extends StatefulWidget {
  const LocalAgent({super.key, required this.models, required this.webModels});

  final List<String> models;
  final List<String> webModels;

  @override
  State<LocalAgent> createState() => _LocalAgentState();
}

class _LocalAgentState extends State<LocalAgent> {
  late String _model =
      (widget.models.isEmpty ? widget.webModels : widget.models).first;
  late final _library = api.agentSkills().then((text) {
    final library = jsonDecode(text) as Map<String, dynamic>;
    return (library['skills'] as List<dynamic>)
        .map((entry) => entry['skill']['name'] as String)
        .toList();
  });
  final _skills = <String>{};
  final _messages = <(String, String, List<String>, bool)>[];
  final _composer = TextEditingController();
  final _scroll = ScrollController();
  api.LocalAgentSession? _session;
  String? _folder;
  String? _webModel;
  Object? _error;
  bool _busy = false;
  bool _paused = false;

  Future<Map<String, dynamic>?> _draft(api.LocalAgentSession session) async {
    final raw = await session.ask(prompt: '/review');
    if (raw == null) return null;
    final result = jsonDecode(raw) as Map<String, dynamic>;
    return result['review_id'] == null ? null : result;
  }

  Future<void> _review() async {
    final session = _session;
    if (session == null || _busy) return;
    final strings = context.strings;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final draft = await _draft(session);
      if (!mounted) return;
      setState(() {
        _busy = false;
        _paused = draft != null;
      });
      final result = await showDialog<Map<String, dynamic>>(
        context: context,
        barrierDismissible: false,
        builder: (_) => AgentReview(
          model: _model,
          initial: draft,
          ask: (prompt) => session.ask(prompt: prompt),
          cancel: session.cancel,
        ),
      );
      if (!mounted) return;
      if (result == null) {
        setState(() => _busy = true);
        final pending = await _draft(session);
        if (mounted) setState(() => _paused = pending != null);
        return;
      }
      setState(() {
        _paused = result['review_id'] != null;
        if (!_paused && result['finish'] != 'discarded') {
          _messages.add((
            strings.agentReview,
            result['text'] as String,
            (result['tools'] as List<dynamic>).cast<String>(),
            result['finish'] == 'length',
          ));
        }
      });
      _scrollToEnd();
    } catch (error) {
      if (mounted) setState(() => _error = error);
    } finally {
      if (mounted) {
        setState(() => _busy = false);
      } else {
        session.dispose();
      }
    }
  }

  @override
  void dispose() {
    if (_session case final session?) {
      if (_busy) {
        unawaited(session.cancel());
      } else {
        session.dispose();
      }
    }
    _composer.dispose();
    _scroll.dispose();
    super.dispose();
  }

  Future<void> _start() async {
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final session = await api.openLocalAgent(
        model: _model,
        workspace: _folder,
        skills: _skills.toList(),
        webModel: _webModel,
      );
      if (!mounted) {
        session.dispose();
        return;
      }
      setState(() => _session = session);
      if (!widget.webModels.contains(_model)) {
        final draft = await _draft(session);
        if (mounted) {
          setState(() => _paused = draft != null);
        } else {
          session.dispose();
        }
      }
    } catch (error) {
      if (mounted) setState(() => _error = error);
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  void _reset() {
    _session?.dispose();
    setState(() {
      _session = null;
      _paused = false;
      _messages.clear();
      _composer.clear();
      _error = null;
    });
  }

  void _scrollToEnd() => WidgetsBinding.instance.addPostFrameCallback((_) {
    if (mounted && _scroll.hasClients) {
      if (!WorkspaceMotion.enabled(context)) {
        _scroll.jumpTo(_scroll.position.maxScrollExtent);
        return;
      }
      unawaited(
        _scroll.animateTo(
          _scroll.position.maxScrollExtent,
          duration: const Duration(milliseconds: 180),
          curve: Curves.easeOut,
        ),
      );
    }
  });

  Future<void> _send() async {
    final session = _session;
    final prompt = _composer.text.trim();
    if (session == null || _busy || _paused || prompt.isEmpty) return;
    if (RegExp(r'^/(review|reply|skip|discard|resume)(\s|$)')
        .hasMatch(prompt)) {
      await _review();
      return;
    }
    final strings = context.strings;
    setState(() {
      _busy = true;
      _error = null;
      _messages.add((strings.localAgentYou, prompt, const [], false));
      _composer.clear();
    });
    _scrollToEnd();
    try {
      final reply = await session.ask(prompt: prompt);
      if (!mounted) return;
      if (reply != null) {
        final result = jsonDecode(reply) as Map<String, dynamic>;
        setState(
          () => _messages.add((
            strings.localAgent,
            result['text'] as String,
            (result['tools'] as List<dynamic>).cast<String>(),
            result['finish'] == 'length',
          )),
        );
        _scrollToEnd();
        return;
      }
      setState(() {
        _messages.removeLast();
        _composer.text = prompt;
      });
    } catch (error) {
      if (mounted) {
        setState(() {
          _messages.removeLast();
          _composer.text = prompt;
          _error = error;
        });
      }
    } finally {
      if (mounted) {
        setState(() => _busy = false);
      } else {
        session.dispose();
      }
    }
  }

  Widget _setup(BuildContext context) {
    final strings = context.strings;
    return ListView(
      children: [
        ModelPickerField(
          label: strings.models,
          value: _model,
          models: widget.models.followedBy(widget.webModels),
          onSelected: _busy ? null : (model) => setState(() => _model = model),
        ),
        if (widget.webModels.contains(_model))
          Padding(
            padding: const EdgeInsets.only(top: 8),
            child: Text(strings.localAgentWebPrimaryHelp),
          ),
        if (widget.webModels.isNotEmpty) ...[
          const SizedBox(height: 14),
          ModelPickerField(
            label: strings.localAgentWebModel,
            value: _webModel ?? '',
            noneLabel: strings.localAgentWebOff,
            models: widget.webModels,
            onSelected: _busy
                ? null
                : (model) =>
                      setState(() => _webModel = model == '' ? null : model),
          ),
          if (_webModel != null)
            Padding(
              padding: const EdgeInsets.only(top: 8),
              child: Text(strings.localAgentWebHelp),
            ),
        ],
        const SizedBox(height: 14),
        Text(strings.localAgentSetup),
        const SizedBox(height: 10),
        Wrap(
          spacing: 8,
          children: [
            OutlinedButton.icon(
              icon: const Icon(CrabforgeSymbols.folderOpen),
              label: Text(strings.localAgentFolder),
              onPressed: _busy
                  ? null
                  : () async {
                      final folder = await getDirectoryPath(
                        initialDirectory: _folder,
                      );
                      if (mounted &&
                          folder != null &&
                          !_busy &&
                          _session == null) {
                        setState(() => _folder = folder);
                      }
                    },
            ),
            if (_folder != null)
              IconButton(
                icon: const Icon(CrabforgeSymbols.close),
                tooltip: strings.remove,
                onPressed: _busy ? null : () => setState(() => _folder = null),
              ),
          ],
        ),
        if (_folder case final String folder) SelectableText(folder),
        const SizedBox(height: 12),
        FutureBuilder<List<String>>(
          future: _library,
          builder: (context, snapshot) {
            if (snapshot.hasError) return SelectableText('${snapshot.error}');
            final names = snapshot.data;
            if (names == null || names.isEmpty) return const SizedBox.shrink();
            return Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(strings.localAgentSkillLabel),
                Wrap(
                  spacing: 8,
                  children: [
                    for (final name in names)
                      FilterChip(
                        label: Text(name),
                        selected: _skills.contains(name),
                        showCheckmark: false,
                        avatar: _skills.contains(name)
                            ? const Icon(CrabforgeSymbols.check, size: 16)
                            : null,
                        onSelected: _busy
                            ? null
                            : (selected) => setState(() {
                                if (selected) {
                                  _skills.add(name);
                                } else {
                                  _skills.remove(name);
                                }
                              }),
                      ),
                  ],
                ),
              ],
            );
          },
        ),
      ],
    );
  }

  Widget _transcript(BuildContext context) {
    final theme = Theme.of(context);
    final strings = context.strings;
    return ListView.separated(
      controller: _scroll,
      padding: const EdgeInsets.symmetric(vertical: 10),
      itemCount: _messages.length,
      separatorBuilder: (_, _) => const SizedBox(height: 12),
      itemBuilder: (context, index) {
        final (name, text, tools, limited) = _messages[index];
        return Card.outlined(
          color: index.isEven ? theme.colorScheme.surfaceContainerLow : null,
          margin: EdgeInsets.zero,
          child: Padding(
            padding: const EdgeInsets.all(14),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(name, style: theme.textTheme.labelLarge),
                const SizedBox(height: 6),
                SelectableText(text),
                if (tools.isNotEmpty || limited) ...[
                  const SizedBox(height: 6),
                  if (tools.isNotEmpty)
                    Text(tools.join(' · '), style: theme.textTheme.labelMedium),
                  if (limited) Text(strings.localAgentOutputLimit),
                ],
              ],
            ),
          ),
        );
      },
    );
  }

  @override
  Widget build(BuildContext context) {
    final strings = context.strings;
    final session = _session;
    final size = MediaQuery.sizeOf(context);
    return PopScope(
      canPop: !_busy,
      child: Dialog(
        clipBehavior: Clip.antiAlias,
        child: SizedBox(
          width: 780,
          height: (size.height - 80).clamp(280, 700).toDouble(),
          child: Padding(
            padding: const EdgeInsets.all(24),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  children: [
                    Expanded(
                      child: Text(
                        strings.localAgent,
                        style: Theme.of(context).textTheme.headlineSmall,
                      ),
                    ),
                    if (session != null)
                      TextButton(
                        onPressed: _busy ? null : _reset,
                        child: Text(strings.localAgentReset),
                      ),
                    IconButton(
                      tooltip: strings.localAgentClose,
                      onPressed: _busy ? null : () => Navigator.pop(context),
                      icon: const Icon(CrabforgeSymbols.close),
                    ),
                  ],
                ),
                if (session != null)
                  Row(
                    children: [
                      Expanded(
                        child: Text(
                          _model,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                        ),
                      ),
                      if (!widget.webModels.contains(_model))
                        Flexible(
                          child: TextButton.icon(
                            onPressed: _busy ? null : _review,
                            icon: const Icon(
                              CrabforgeSymbols.article,
                              size: 18,
                            ),
                            label: Text(
                              strings.agentReview,
                              overflow: TextOverflow.ellipsis,
                            ),
                          ),
                        ),
                    ],
                  ),
                const SizedBox(height: 12),
                Expanded(
                  child: session == null
                      ? _setup(context)
                      : _transcript(context),
                ),
                if (_error case final error?)
                  ConstrainedBox(
                    constraints: const BoxConstraints(maxHeight: 80),
                    child: SingleChildScrollView(
                      child: SelectableText(
                        '$error',
                        style: TextStyle(
                          color: Theme.of(context).colorScheme.error,
                        ),
                      ),
                    ),
                  ),
                if (_busy) const LinearProgressIndicator(),
                const SizedBox(height: 12),
                if (session == null)
                  FilledButton(
                    onPressed: _busy ? null : _start,
                    child: Text(strings.localAgentBegin),
                  )
                else if (_paused)
                  FilledButton(
                    onPressed: _busy ? null : _review,
                    child: Text(strings.memorySyncPreview),
                  )
                else
                  Row(
                    crossAxisAlignment: CrossAxisAlignment.end,
                    children: [
                      Expanded(
                        child: TextField(
                          controller: _composer,
                          enabled: !_busy,
                          minLines: 1,
                          maxLines: 4,
                          decoration: InputDecoration(
                            labelText: strings.localAgentPrompt,
                            hintText: _webModel == null
                                ? null
                                : strings.localAgentWebHint,
                          ),
                        ),
                      ),
                      const SizedBox(width: 12),
                      if (_busy)
                        OutlinedButton(
                          onPressed: session.cancel,
                          child: Text(strings.localAgentStop),
                        )
                      else
                        FilledButton(
                          onPressed: _send,
                          child: Text(strings.localAgentSend),
                        ),
                    ],
                  ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
