import 'dart:async';
import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import 'backend_error.dart';
import 'integration_icon.dart';
import 'language.dart';
import 'material_symbols.dart';
import 'src/rust/api.dart' as api;

class SubscriptionConnection extends StatefulWidget {
  const SubscriptionConnection({
    super.key,
    this.antigravity = false,
    required this.configured,
    required this.onConnected,
  });

  final bool configured;
  final bool antigravity;
  final Future<void> Function() onConnected;

  @override
  State<SubscriptionConnection> createState() => _SubscriptionConnectionState();
}

class _SubscriptionConnectionState extends State<SubscriptionConnection> {
  Timer? poll;
  int revision = 0;
  bool busy = false;
  bool browser = false;
  bool? connected;
  String? url, code, error;
  bool? cliAvailable;

  bool get waiting => browser || code != null;
  String get client => widget.antigravity ? 'agy' : 'codex';

  @override
  void initState() {
    super.initState();
    checkCli();
  }

  Future<void> checkCli() async {
    try {
      final executable = await api.desktopClientExecutable(client: client);
      if (mounted) setState(() => cliAvailable = executable != null);
    } catch (failure) {
      if (mounted) {
        setState(() {
          cliAvailable = false;
          error = backendError(failure);
        });
      }
    }
  }

  @override
  void dispose() {
    poll?.cancel();
    super.dispose();
  }

  Future<void> read(Future<String> Function() request, int expected) async {
    final result = jsonDecode(await request()) as Map<String, dynamic>;
    if (!mounted || revision != expected) return;
    final deviceCode = result['code'] as String?;
    if (result['browser'] == true || deviceCode != null) {
      setState(() {
        browser = result['browser'] == true;
        url = result['url'] as String?;
        code = deviceCode;
      });
      return;
    }
    await finish();
  }

  Future<void> finish() async {
    setState(() {
      connected = true;
      clearAuthorization();
    });
    await widget.onConnected();
  }

  void clearAuthorization() {
    browser = false;
    code = null;
    url = null;
  }

  void schedulePoll() {
    if (!waiting || poll != null) return;
    final expected = revision;
    poll = Timer(const Duration(seconds: 2), () async {
      poll = null;
      try {
        if (widget.antigravity) {
          final done = await api.pollAntigravityLogin();
          if (done && mounted && revision == expected) await finish();
        } else {
          await read(api.pollChatgptLogin, expected);
        }
      } catch (failure) {
        if (mounted && revision == expected) {
          setState(() {
            clearAuthorization();
            error = backendError(failure);
          });
        }
      }
      if (mounted && revision == expected) schedulePoll();
    });
  }

  Future<void> connect({required bool deviceCode}) => action(() async {
    if (widget.antigravity) {
      await api.connectAntigravity();
      if (mounted) setState(() => browser = true);
      return;
    }
    await read(() => api.connectChatgpt(deviceCode: deviceCode), revision);
    if (mounted && browser) await api.openChatgptLogin();
  });

  Future<void> retryDetection() => action(checkCli);

  Future<void> action(Future<void> Function() run) async {
    if (busy) return;
    revision++;
    poll?.cancel();
    poll = null;
    setState(() {
      busy = true;
      error = null;
    });
    try {
      await run();
    } catch (failure) {
      if (mounted) setState(() => error = backendError(failure));
    } finally {
      if (mounted) {
        setState(() => busy = false);
        schedulePoll();
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final strings = context.strings;
    final theme = Theme.of(context);
    return Card.outlined(
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Row(
              children: [
                IntegrationIcon.provider(
                  widget.antigravity ? 'antigravity' : 'openai',
                  size: 24,
                ),
                const SizedBox(width: 12),
                Expanded(
                  child: Text(
                    widget.antigravity
                        ? strings.antigravitySubscription
                        : strings.chatgptSubscription,
                    style: theme.textTheme.titleMedium,
                  ),
                ),
              ],
            ),
            const SizedBox(height: 8),
            Text(
              (connected ?? widget.configured)
                  ? strings.chatgptConnected
                  : widget.antigravity
                  ? strings.antigravitySubscriptionHelp
                  : strings.chatgptSubscriptionHelp,
            ),
            if (cliAvailable == false && error == null && !waiting) ...[
              const SizedBox(height: 8),
              Text(strings.subscriptionCliMissing),
            ],
            if (browser) ...[
              const SizedBox(height: 12),
              Text(
                widget.antigravity
                    ? strings.antigravityBrowserHelp
                    : strings.chatgptBrowserHelp,
              ),
            ],
            if (code case final String value) ...[
              const SizedBox(height: 12),
              Text(strings.chatgptDeviceHelp),
              Row(
                children: [
                  Expanded(child: SelectableText(url!)),
                  IconButton(
                    tooltip: strings.chatgptCopyUrl,
                    onPressed: () =>
                        Clipboard.setData(ClipboardData(text: url!)),
                    icon: const Icon(CrabforgeSymbols.contentCopy),
                  ),
                ],
              ),
              Row(
                children: [
                  SelectableText(value, style: theme.textTheme.titleLarge),
                  IconButton(
                    tooltip: strings.chatgptCopyCode,
                    onPressed: () =>
                        Clipboard.setData(ClipboardData(text: value)),
                    icon: const Icon(CrabforgeSymbols.contentCopy),
                  ),
                ],
              ),
            ],
            if (error case final String message)
              SelectableText(
                message,
                style: TextStyle(color: theme.colorScheme.error),
              ),
            if (busy || (cliAvailable == null && error == null))
              const LinearProgressIndicator(),
            const SizedBox(height: 8),
            Wrap(
              spacing: 8,
              runSpacing: 4,
              children: [
                if (!waiting) ...[
                  if (cliAvailable == false) ...[
                    FilledButton.tonal(
                      onPressed: busy
                          ? null
                          : () => action(
                              () => api.openClientInstallation(client: client),
                            ),
                      child: Text(strings.clientInstallGuide),
                    ),
                    TextButton(
                      onPressed: busy ? null : retryDetection,
                      child: Text(strings.reload),
                    ),
                  ] else if (cliAvailable == true) ...[
                    FilledButton.tonal(
                      onPressed: busy ? null : () => connect(deviceCode: false),
                      child: Text(
                        (connected ?? widget.configured)
                            ? strings.readModels
                            : widget.antigravity
                            ? strings.antigravityConnect
                            : strings.chatgptConnect,
                      ),
                    ),
                    if (!widget.antigravity &&
                        !(connected ?? widget.configured))
                      TextButton(
                        onPressed: busy
                            ? null
                            : () => connect(deviceCode: true),
                        child: Text(strings.chatgptUseDeviceCode),
                      ),
                  ],
                ] else ...[
                  if (!widget.antigravity)
                    FilledButton.tonal(
                      onPressed: busy
                          ? null
                          : () => action(api.openChatgptLogin),
                      child: Text(strings.chatgptOpenVerification),
                    ),
                  TextButton(
                    onPressed: busy
                        ? null
                        : () => action(() async {
                            if (widget.antigravity) {
                              await api.cancelAntigravityLogin();
                            } else {
                              await api.cancelChatgptLogin();
                            }
                            if (mounted) setState(clearAuthorization);
                          }),
                    child: Text(strings.cancel),
                  ),
                ],
                if (!waiting &&
                    cliAvailable == true &&
                    (connected ?? widget.configured))
                  TextButton(
                    onPressed: busy
                        ? null
                        : () => action(() async {
                            if (widget.antigravity) {
                              await api.disconnectAntigravity();
                            } else {
                              await api.disconnectChatgpt();
                            }
                            if (mounted) setState(() => connected = false);
                          }),
                    child: Text(strings.chatgptDisconnect),
                  ),
              ],
            ),
          ],
        ),
      ),
    );
  }
}
