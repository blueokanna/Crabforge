import 'package:flutter/material.dart';

import 'language.dart';

class OtelSettings extends StatefulWidget {
  const OtelSettings({super.key, required this.settings});

  final Map<String, dynamic> settings;

  @override
  State<OtelSettings> createState() => _OtelSettingsState();
}

class _OtelSettingsState extends State<OtelSettings> {
  late bool enabled = widget.settings['otel_enabled'] == true;
  late bool metrics = widget.settings['otel_metrics'] == true;
  late String endpoint = widget.settings['otel_endpoint'] ?? '';

  bool get valid {
    if (endpoint.isEmpty) return !enabled;
    final uri = Uri.tryParse(endpoint);
    return endpoint.length <= 2048 &&
        uri != null &&
        (uri.scheme == 'https' || uri.scheme == 'http') &&
        uri.host.isNotEmpty &&
        uri.userInfo.isEmpty &&
        !uri.hasQuery &&
        !uri.hasFragment;
  }

  @override
  Widget build(BuildContext context) {
    final strings = context.strings;
    return AlertDialog(
      scrollable: true,
      title: Text(strings.otelExport),
      content: SizedBox(
        width: 440,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text(strings.otelHelp),
            SwitchListTile(
              contentPadding: EdgeInsets.zero,
              title: Text(strings.otelExport),
              value: enabled,
              onChanged: (v) => setState(() => enabled = v),
            ),
            const SizedBox(height: 10),
            TextFormField(
              initialValue: endpoint,
              keyboardType: TextInputType.url,
              autocorrect: false,
              enableSuggestions: false,
              decoration: InputDecoration(
                labelText: strings.otelEndpoint,
                hintText: 'http://localhost:4318',
                errorText: !valid && endpoint.isNotEmpty
                    ? strings.otelInvalid
                    : null,
                errorMaxLines: 3,
              ),
              onChanged: (v) => setState(() => endpoint = v.trim()),
            ),
            SwitchListTile(
              contentPadding: EdgeInsets.zero,
              title: Text(strings.otelMetrics),
              value: metrics,
              onChanged: enabled ? (v) => setState(() => metrics = v) : null,
            ),
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: Text(strings.cancel),
        ),
        FilledButton(
          onPressed: valid
              ? () => Navigator.pop(context, <String, dynamic>{
                  'otel_enabled': enabled,
                  'otel_endpoint': endpoint,
                  'otel_metrics': metrics,
                })
              : null,
          child: Text(strings.save),
        ),
      ],
    );
  }
}
