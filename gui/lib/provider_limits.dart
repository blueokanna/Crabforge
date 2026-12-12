import 'package:flutter/material.dart';

import 'language.dart';

const providerLimitFields = {
  'max_concurrency',
  'max_sessions',
  'max_rpm',
  'queue_limit',
  'queue_wait',
  'max_accounts',
  'account_concurrency',
};

class ProviderLimits extends StatefulWidget {
  const ProviderLimits({
    super.key,
    required this.provider,
    required this.accounts,
  });
  final Map<String, dynamic> provider;
  final List<String> accounts;

  @override
  State<ProviderLimits> createState() => _ProviderLimitsState();
}

class _ProviderLimitsState extends State<ProviderLimits> {
  final form = GlobalKey<FormState>();
  late final values = <String, dynamic>{...widget.provider};
  late final overrides = Map<String, int>.from(
    values['account_concurrency'] ?? const {},
  );
  late final ids = {...widget.accounts, ...overrides.keys};

  Widget number(String field, String label, int max, {bool account = false}) {
    final source = account ? overrides : values;
    final inherits =
        account ||
        (values['subscription_plugin'] != null &&
            (field == 'max_concurrency' || field == 'max_accounts'));
    return TextFormField(
      key: ValueKey(account ? 'account-limit-$field' : 'provider-limit-$field'),
      initialValue: source[field]?.toString() ?? '',
      keyboardType: TextInputType.number,
      decoration: InputDecoration(
        labelText: label,
        hintText: inherits ? null : '0',
        helperText: '0 – $max',
      ),
      autovalidateMode: AutovalidateMode.onUserInteraction,
      validator: (text) {
        final value = text?.trim() ?? '';
        if (value.isEmpty) return null;
        final n = int.tryParse(value, radix: 10);
        return n != null && n >= 0 && n <= max ? null : '0 – $max';
      },
      onSaved: (text) {
        final n = int.tryParse(text?.trim() ?? '', radix: 10);
        if (n == null || (!inherits && n == 0)) {
          source.remove(field);
        } else {
          source[field] = n;
        }
      },
    );
  }

  @override
  Widget build(BuildContext context) {
    final s = context.strings;
    const width = 540.0;
    const spacing = 16.0;
    final twoColumns =
        MediaQuery.sizeOf(context).width >= 680 &&
        MediaQuery.textScalerOf(context).scale(16) <= 18;
    return AlertDialog(
      scrollable: true,
      title: Text('${s.providerLimits} · ${values['id']}'),
      content: SizedBox(
        width: width,
        child: Form(
          key: form,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Text(s.providerLimitsHelp),
              const SizedBox(height: 18),
              Wrap(
                spacing: spacing,
                runSpacing: 14,
                children: [
                  for (final field in [
                    number('max_concurrency', s.keyConcurrency, 1000),
                    number('max_sessions', s.keySessions, 1000),
                    number('max_rpm', s.providerRpm, 10000),
                    if (values['subscription_plugin'] != null ||
                        values.containsKey('max_accounts'))
                      number('max_accounts', s.providerActiveAccounts, 1000),
                    number('queue_limit', s.providerQueueSize, 10000),
                    number('queue_wait', s.providerQueueWait, 3600),
                  ])
                    SizedBox(
                      width: twoColumns ? (width - spacing) / 2 : width,
                      child: field,
                    ),
                ],
              ),
              if (ids.isNotEmpty) ...[
                const Divider(height: 32),
                Text(s.providerOverridesHelp),
                for (final id in ids)
                  Padding(
                    padding: const EdgeInsets.only(top: 14),
                    child: number(id, id, 1000, account: true),
                  ),
              ],
            ],
          ),
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: Text(s.cancel),
        ),
        FilledButton(
          onPressed: () {
            if (!form.currentState!.validate()) return;
            form.currentState!.save();
            values.remove('account_concurrency');
            if (overrides.isNotEmpty) values['account_concurrency'] = overrides;
            Navigator.pop(context, values);
          },
          child: Text(s.save),
        ),
      ],
    );
  }
}
