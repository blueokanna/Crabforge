import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import 'language.dart';
import 'material_symbols.dart';

class AgentReview extends StatefulWidget {
  const AgentReview({
    super.key,
    required this.model,
    required this.ask,
    required this.cancel,
    this.initial,
  });

  final String model;
  final Future<String?> Function(String) ask;
  final VoidCallback cancel;
  final Map<String, dynamic>? initial;

  @override
  State<AgentReview> createState() => _AgentReviewState();
}

class _AgentReviewState extends State<AgentReview> {
  final _goal = TextEditingController();
  final _excerpts = [TextEditingController(), TextEditingController()];
  final _format = TextEditingController();
  final _answer = TextEditingController();
  late Map<String, dynamic>? _draft = widget.initial;
  bool _busy = false;
  bool _copied = false;
  Object? _error;

  @override
  void dispose() {
    for (final field in [_goal, ..._excerpts, _format, _answer]) {
      field.dispose();
    }
    super.dispose();
  }

  Future<void> _submit(String input) async {
    if (_busy) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    var completed = false;
    try {
      final raw = await widget.ask(input);
      if (!mounted) return;
      if (raw == null) return;
      final result = jsonDecode(raw) as Map<String, dynamic>;
      if (result['review_id'] != null) {
        for (final field in [_goal, ..._excerpts, _format]) {
          field.clear();
        }
        setState(() => _draft = result);
      } else {
        completed = true;
        Navigator.pop(context, result);
      }
    } catch (error) {
      if (mounted) setState(() => _error = error);
    } finally {
      // A cancelled inference can already have saved the imported response.
      if (!completed && mounted && input.startsWith('/reply ')) {
        try {
          final raw = await widget.ask('/review');
          if (mounted && raw != null) {
            final latest = jsonDecode(raw) as Map<String, dynamic>;
            if (latest['review_id'] == _draft?['review_id']) {
              setState(() => _draft = latest);
            }
          }
        } catch (error) {
          if (mounted) setState(() => _error ??= error);
        }
      }
      if (mounted) setState(() => _busy = false);
    }
  }

  void _prepare() {
    final fields = {
      'goal': _goal.text.trim(),
      'excerpts': [
        for (final field in _excerpts)
          if (field.text.trim().isNotEmpty) field.text,
      ],
      if (_format.text.trim().isNotEmpty) 'format': _format.text.trim(),
    };
    _submit('/review ${jsonEncode(fields)}');
  }

  Future<void> _copy(String text) async {
    try {
      await Clipboard.setData(ClipboardData(text: text));
      if (mounted) setState(() => _copied = true);
    } catch (error) {
      if (mounted) setState(() => _error = error);
    }
  }

  Widget _field(
    TextEditingController controller,
    String label,
    int limit, {
    int lines = 1,
    bool source = false,
  }) => Padding(
    padding: const EdgeInsets.only(top: 14),
    child: TextField(
      controller: controller,
      enabled: !_busy,
      minLines: lines,
      maxLines: source ? 8 : 5,
      style: source
          ? const TextStyle(fontFamily: 'monospace', fontSize: 13)
          : null,
      autocorrect: false,
      enableSuggestions: false,
      decoration: InputDecoration(
        labelText: label,
        helperText: '≤ $limit B',
        isDense: true,
        border: const OutlineInputBorder(),
      ),
    ),
  );

  @override
  Widget build(BuildContext context) {
    final s = context.strings;
    final theme = Theme.of(context);
    final draft = _draft;
    final id = draft?['review_id'];
    final paused = draft?['finish'] == 'paused';
    return PopScope(
      canPop: !_busy,
      child: AlertDialog(
        insetPadding: const EdgeInsets.symmetric(vertical: 16, horizontal: 20),
        title: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(s.agentReview),
            Text(
              widget.model,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: theme.textTheme.labelLarge?.copyWith(
                color: theme.colorScheme.primary,
              ),
            ),
          ],
        ),
        content: SizedBox(
          width: 620,
          child: SingleChildScrollView(
            key: ValueKey(id),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              mainAxisSize: MainAxisSize.min,
              children: [
                Text(s.agentReviewPrivacy),
                if (draft == null) ...[
                  _field(_goal, s.agentReviewGoal, 2048, lines: 2),
                  for (var i = 0; i < 2; i++)
                    _field(
                      _excerpts[i],
                      '${s.agentReviewExcerpt} ${i + 1}',
                      4096,
                      source: true,
                      lines: 2,
                    ),
                  _field(_format, s.agentReviewFormat, 1024),
                ] else ...[
                  const SizedBox(height: 14),
                  DecoratedBox(
                    decoration: BoxDecoration(
                      color: theme.colorScheme.surfaceContainerHighest,
                      borderRadius: BorderRadius.circular(14),
                    ),
                    child: Padding(
                      padding: const EdgeInsets.all(16),
                      child: SelectableText(
                        draft['text'] as String,
                        style: theme.textTheme.bodyMedium?.copyWith(
                          fontFamily: 'monospace',
                          height: 1.5,
                        ),
                      ),
                    ),
                  ),
                  Align(
                    alignment: Alignment.centerRight,
                    child: TextButton.icon(
                      onPressed: _busy
                          ? null
                          : () => _copy(draft['text'] as String),
                      icon: Icon(
                        _copied
                            ? CrabforgeSymbols.check
                            : CrabforgeSymbols.contentCopy,
                        size: 18,
                      ),
                      label: Text(s.agentReviewCopy),
                    ),
                  ),
                  if (paused)
                    Text(s.agentReviewSaved)
                  else
                    _field(_answer, s.agentReviewReply, 32768, lines: 3),
                ],
                const SizedBox(height: 12),
                Text(s.agentReviewContext, style: theme.textTheme.bodySmall),
                if (draft != null && !_busy)
                  Wrap(
                    alignment: WrapAlignment.spaceBetween,
                    children: [
                      TextButton(
                        onPressed: () => _submit('/discard $id'),
                        child: Text(s.agentReviewDiscard),
                      ),
                      TextButton(
                        onPressed: () => _submit('/skip $id'),
                        child: Text(s.agentReviewSkip),
                      ),
                    ],
                  ),
                if (_busy) const LinearProgressIndicator(),
              ],
            ),
          ),
        ),
        actions: [
          if (_error != null)
            ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: 560, maxHeight: 60),
              child: SingleChildScrollView(
                child: SelectableText(
                  '$_error',
                  style: TextStyle(color: theme.colorScheme.error),
                ),
              ),
            ),
          if (_busy)
            OutlinedButton(
              onPressed: widget.cancel,
              child: Text(s.localAgentStop),
            )
          else ...[
            TextButton(
              onPressed: () => Navigator.pop(context, draft),
              child: Text(draft == null ? s.cancel : s.agentReviewPause),
            ),
            if (paused)
              FilledButton(
                onPressed: () => _submit('/resume $id'),
                child: Text(s.agentReviewResume),
              )
            else
              ValueListenableBuilder<TextEditingValue>(
                valueListenable: draft == null ? _goal : _answer,
                builder: (context, input, child) => FilledButton(
                  onPressed: input.text.trim().isEmpty
                      ? null
                      : draft == null
                      ? _prepare
                      : () => _submit('/reply $id ${_answer.text.trim()}'),
                  child: Text(
                    draft == null ? s.memorySyncPreview : s.agentReviewImport,
                  ),
                ),
              ),
          ],
        ],
      ),
    );
  }
}
