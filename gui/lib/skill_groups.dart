part of 'agent_skills.dart';

typedef _SkillLibrary = ({
  Map<String, _Json> skills,
  Map<String?, List<String>> sections,
  Map<String, String> membership,
  Map<String, List<_Json>> placements,
  List<MapEntry<String, List<_Json>>> missing,
  String revision,
});

_SkillLibrary _projectSkills(_Json result) {
  final skills = <String, _Json>{
    for (final entry in (result['skills'] as List).cast<_Json>())
      entry['skill']['name'] as String: entry,
  };
  final sections = <String?, List<String>>{};
  final membership = <String, String>{};
  for (final group in (result['groups'] as List).cast<_Json>()) {
    final title = group['name'] as String;
    final ids = List<String>.from(group['skills']);
    sections[title] = ids;
    for (final id in ids) {
      membership[id] = title;
    }
  }
  final others = skills.keys
      .where((id) => !membership.containsKey(id))
      .toList();
  if (others.isNotEmpty) sections[null] = others;
  final placements = <String, List<_Json>>{};
  for (final row in (result['placements'] as List).cast<_Json>()) {
    (placements[row['name'] as String] ??= []).add(row);
  }
  return (
    skills: skills,
    sections: sections,
    membership: membership,
    placements: placements,
    missing: placements.entries
        .where((e) => !skills.containsKey(e.key))
        .toList(),
    revision: result['group_revision'] as String,
  );
}

class _GroupHeading extends StatelessWidget {
  const _GroupHeading({required this.title, required this.count, this.edit});
  final String title;
  final int count;
  final VoidCallback? edit;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Padding(
      padding: const EdgeInsets.only(
        top: MaterialSpacing.medium,
        bottom: MaterialSpacing.small,
      ),
      child: Row(
        spacing: MaterialSpacing.small,
        children: [
          Icon(CrabforgeSymbols.folder, color: theme.colorScheme.primary),
          Expanded(child: Text(title, style: theme.textTheme.titleMedium)),
          Text(
            MaterialLocalizations.of(context).formatDecimal(count),
            style: theme.textTheme.labelLarge,
          ),
          if (edit != null)
            IconButton(
              tooltip: context.strings.editSkillGroup,
              onPressed: edit,
              icon: const Icon(CrabforgeSymbols.edit),
            ),
        ],
      ),
    );
  }
}

class _SkillGroupEditor extends StatefulWidget {
  const _SkillGroupEditor({required this.library, this.name});
  final _SkillLibrary library;
  final String? name;

  @override
  State<_SkillGroupEditor> createState() => _SkillGroupEditorState();
}

class _SkillGroupEditorState extends State<_SkillGroupEditor> {
  late final _name = TextEditingController(text: widget.name);
  late final _selected = <String>{
    if (widget.name != null) ...widget.library.sections[widget.name]!,
  };
  late List<String> _visible = widget.library.skills.keys.toList();
  bool _busy = false;
  String? _error;

  @override
  void dispose() {
    _name.dispose();
    super.dispose();
  }

  void _filter(String text) {
    final query = text.trim().toLowerCase();
    setState(() {
      _visible = widget.library.skills.keys
          .where(
            (id) =>
                id.contains(query) ||
                (widget.library.membership[id]?.toLowerCase().contains(query) ??
                    false),
          )
          .toList();
    });
  }

  Future<void> _submit({bool dissolve = false}) async {
    if (dissolve) {
      final ok = await showDialog<bool>(
        context: context,
        builder: (context) => AlertDialog(
          title: Text(context.strings.confirmRemove(widget.name!)),
          actions: [
            TextButton(
              onPressed: () => Navigator.pop(context),
              child: Text(context.strings.cancel),
            ),
            FilledButton(
              onPressed: () => Navigator.pop(context, true),
              child: Text(context.strings.ungroupSkills),
            ),
          ],
        ),
      );
      if (!mounted || ok != true) return;
    }
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final revision = widget.library.revision;
      final result = dissolve
          ? await api.removeSkillGroup(name: widget.name!, revision: revision)
          : await api.saveSkillGroup(
              name: _name.text.trim(),
              old: widget.name,
              skills: _selected.toList(),
              revision: revision,
            );
      if (mounted) Navigator.pop(context, result);
    } catch (error) {
      if (mounted) {
        setState(() {
          _busy = false;
          _error = backendError(error);
        });
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final strings = context.strings;
    final local = MaterialLocalizations.of(context);
    final theme = Theme.of(context);
    final name = _name.text.trim();
    final duplicate =
        name != widget.name && widget.library.sections.containsKey(name);
    final ready =
        !_busy && !duplicate && name.isNotEmpty && _selected.isNotEmpty;
    return PopScope(
      canPop: !_busy,
      child: Dialog(
        child: SizedBox(
          width: 520,
          height: 600,
          child: Padding(
            padding: const EdgeInsets.all(MaterialSpacing.inset),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Expanded(
                  child: CustomScrollView(
                    slivers: [
                      SliverToBoxAdapter(
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.stretch,
                          spacing: MaterialSpacing.medium,
                          children: [
                            Text(
                              widget.name == null
                                  ? strings.newGroup
                                  : strings.editSkillGroup,
                              style: theme.textTheme.titleLarge,
                            ),
                            Text(
                              strings.skillGroupHelp,
                              style: theme.textTheme.bodyMedium,
                            ),
                            TextField(
                              key: const ValueKey('skill-group-name'),
                              controller: _name,
                              autofocus: widget.name == null,
                              enabled: !_busy,
                              maxLength: 128,
                              decoration: InputDecoration(
                                labelText: strings.agentResourceName,
                                errorText: duplicate
                                    ? strings.duplicateGroup
                                    : null,
                              ),
                              onChanged: (_) => setState(() {}),
                            ),
                            TextField(
                              key: const ValueKey('skill-group-filter'),
                              enabled: !_busy,
                              onChanged: _filter,
                              decoration: InputDecoration(
                                prefixIcon: const Icon(CrabforgeSymbols.search),
                                labelText: local.searchFieldLabel,
                              ),
                            ),
                            if (_visible.isEmpty)
                              Text(strings.noMatchingSkills),
                          ],
                        ),
                      ),
                      SliverList.builder(
                        itemCount: _visible.length,
                        itemBuilder: (context, index) {
                          final id = _visible[index];
                          final group = widget.library.membership[id];
                          final checked = _selected.contains(id);
                          return CheckboxListTile(
                            key: ValueKey('skill-group-member-$id'),
                            title: Text(id),
                            subtitle: group == null || group == widget.name
                                ? null
                                : Text(group),
                            value: checked,
                            selected: checked,
                            controlAffinity: ListTileControlAffinity.leading,
                            onChanged: _busy
                                ? null
                                : (on) => setState(() {
                                    if (on == true) {
                                      _selected.add(id);
                                    } else {
                                      _selected.remove(id);
                                    }
                                  }),
                          );
                        },
                      ),
                    ],
                  ),
                ),
                if (_busy) const LinearProgressIndicator(),
                if (_error != null)
                  Text(
                    _error!,
                    style: TextStyle(color: theme.colorScheme.error),
                  ),
                Wrap(
                  alignment: WrapAlignment.end,
                  spacing: MaterialSpacing.small,
                  children: [
                    if (widget.name != null)
                      TextButton(
                        onPressed: _busy ? null : () => _submit(dissolve: true),
                        child: Text(strings.ungroupSkills),
                      ),
                    TextButton(
                      onPressed: _busy ? null : () => Navigator.pop(context),
                      child: Text(strings.cancel),
                    ),
                    FilledButton(
                      onPressed: ready ? _submit : null,
                      child: Text(strings.save),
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
