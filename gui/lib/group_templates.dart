import 'package:flutter/material.dart';

import 'editors.dart' show JsonMap;
import 'language.dart';

typedef TemplateChoice = ({String kind, String name});

class GroupTemplates extends StatefulWidget {
  const GroupTemplates({super.key, required this.templates});

  final List<JsonMap> templates;

  @override
  State<GroupTemplates> createState() => _GroupTemplatesState();
}

class _GroupTemplatesState extends State<GroupTemplates> {
  late String? kind = widget.templates
      .where((t) => t['need'] == null)
      .firstOrNull?['kind'];
  String name = '';

  @override
  Widget build(BuildContext context) {
    final s = context.strings;
    final labels = {
      'smart': s.templateSmart,
      'thrifty': s.templateThrifty,
      'steady': s.templateSteady,
      'plan': s.templatePlan,
      'fast': s.templateFast,
      'even': s.templateEven,
    };
    final requirements = {
      'provider': s.groupNeedsProvider,
      'providers': s.templateNeedsProviders,
      'cheap': s.templateNeedsCheap,
      'plan': s.templateNeedsPlan,
      'classifier': s.templateNeedsClassifier,
    };
    return AlertDialog(
      title: Text(s.routingTemplates),
      scrollable: true,
      content: SizedBox(
        width: 540,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          mainAxisSize: MainAxisSize.min,
          children: [
            Text(s.templateHelp),
            const SizedBox(height: 12),
            RadioGroup<String>(
              groupValue: kind,
              onChanged: (value) => setState(() => kind = value),
              child: Column(
                children: [
                  for (final t in widget.templates)
                    RadioListTile<String>(
                      key: ValueKey('template-${t['kind']}'),
                      value: t['kind'],
                      enabled: t['need'] == null,
                      selected: t['kind'] == kind,
                      contentPadding: EdgeInsets.zero,
                      title: Text(labels[t['kind']]!),
                      subtitle: Text(
                        requirements[t['need']] ??
                            [
                              (t['members'] as List).join(' → '),
                              if (t['classifier'] case final String classifier)
                                '${s.templateClassifier} · $classifier',
                            ].join('\n'),
                      ),
                    ),
                ],
              ),
            ),
            if (kind != null) ...[
              const SizedBox(height: 12),
              TextFormField(
                key: const ValueKey('template-name'),
                decoration: InputDecoration(
                  labelText: s.templateName,
                  hintText: labels[kind],
                ),
                onChanged: (value) => name = value.trim(),
              ),
            ],
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: Text(s.cancel),
        ),
        FilledButton(
          onPressed: kind == null
              ? null
              : () => Navigator.pop<TemplateChoice>(context, (
                  kind: kind!,
                  name: name.isEmpty ? labels[kind]! : name,
                )),
          child: Text(s.createGroup),
        ),
      ],
    );
  }
}
