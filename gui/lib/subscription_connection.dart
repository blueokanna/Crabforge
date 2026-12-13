import 'dart:async';
import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import 'appearance.dart';
import 'backend_error.dart';
import 'integration_icon.dart';
import 'language.dart';
import 'local_clients.dart';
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

  @override
  void didUpdateWidget(SubscriptionConnection oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.configured != widget.configured) connected = null;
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
        await read(api.pollChatgptLogin, expected);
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
    await read(() => api.connectChatgpt(deviceCode: deviceCode), revision);
    if (mounted && browser) await api.openChatgptLogin();
  });

  Future<void> retryDetection() => action(checkCli);

  Widget _resize({required Widget child}) {
    // A zero-duration AnimatedSize can request another layout while the
    // current layout is still measuring a text-scale change.
    if (MediaQuery.disableAnimationsOf(context)) return child;
    return AnimatedSize(
      alignment: AlignmentDirectional.topStart,
      duration: MaterialMotion.standard,
      curve: MaterialMotion.spatial,
      child: child,
    );
  }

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
    final configured = connected ?? widget.configured;
    final colors = theme.colorScheme;
    return Card.filled(
      color: colors.surfaceContainerLowest,
      shape: RoundedRectangleBorder(
        borderRadius: MaterialShape.largeIncreased,
        side: MediaQuery.highContrastOf(context)
            ? BorderSide(color: colors.outline)
            : BorderSide.none,
      ),
      child: _resize(
        child: Padding(
          padding: const EdgeInsets.all(MaterialSpacing.inset),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(
                children: [
                  IntegrationEmblem(
                    active: cliAvailable == true,
                    child: IntegrationIcon.provider(
                      widget.antigravity ? 'antigravity' : 'openai',
                      size: 26,
                    ),
                  ),
                  const SizedBox(width: MaterialSpacing.medium),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Semantics(
                          header: true,
                          child: Text(
                            widget.antigravity
                                ? 'Antigravity CLI'
                                : strings.chatgptSubscription,
                            style: theme.textTheme.titleMedium,
                          ),
                        ),
                        if (cliAvailable != null)
                          Text(
                            cliAvailable!
                                ? strings.clientCliReady
                                : strings.clientNotDetected,
                            style: theme.textTheme.labelMedium?.copyWith(
                              color: cliAvailable!
                                  ? colors.primary
                                  : colors.onSurfaceVariant,
                            ),
                          ),
                      ],
                    ),
                  ),
                ],
              ),
              const SizedBox(height: MaterialSpacing.medium),
              Text(
                widget.antigravity
                    ? strings.antigravitySubscriptionHelp
                    : configured
                    ? strings.chatgptConnected
                    : strings.chatgptSubscriptionHelp,
                style: theme.textTheme.bodyMedium?.copyWith(
                  color: colors.onSurfaceVariant,
                ),
              ),
              if (browser) ...[
                const SizedBox(height: MaterialSpacing.medium),
                Semantics(
                  liveRegion: true,
                  child: Text(strings.chatgptBrowserHelp),
                ),
              ],
              if (code case final String value) ...[
                const SizedBox(height: MaterialSpacing.medium),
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
                    Expanded(
                      child: SelectableText(
                        value,
                        style: theme.textTheme.titleLarge,
                      ),
                    ),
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
                Semantics(
                  liveRegion: true,
                  child: Container(
                    margin: const EdgeInsets.only(top: MaterialSpacing.medium),
                    padding: const EdgeInsets.all(MaterialSpacing.medium),
                    decoration: BoxDecoration(
                      color: colors.errorContainer,
                      borderRadius: MaterialShape.medium,
                    ),
                    child: SelectableText(
                      message,
                      style: theme.textTheme.bodyMedium?.copyWith(
                        color: colors.onErrorContainer,
                      ),
                    ),
                  ),
                ),
              if (busy || (cliAvailable == null && error == null))
                const Padding(
                  padding: EdgeInsets.only(top: MaterialSpacing.medium),
                  child: LinearProgressIndicator(),
                ),
              const SizedBox(height: MaterialSpacing.large),
              Wrap(
                spacing: MaterialSpacing.small,
                runSpacing: MaterialSpacing.compact,
                children: [
                  if (!waiting) ...[
                    if (cliAvailable == false) ...[
                      FilledButton.tonal(
                        onPressed: busy
                            ? null
                            : () => action(
                                () =>
                                    api.openClientInstallation(client: client),
                              ),
                        child: Text(strings.clientInstallGuide),
                      ),
                      TextButton(
                        onPressed: busy ? null : retryDetection,
                        child: Text(strings.reload),
                      ),
                    ] else if (widget.antigravity && cliAvailable == true)
                      FilledButton.tonalIcon(
                        onPressed: busy
                            ? null
                            : () => showDialog<void>(
                                context: context,
                                builder: (_) => const AntigravityQuota(),
                              ),
                        icon: const Icon(CrabforgeSymbols.terminal),
                        label: Text(strings.accountUsage),
                      )
                    else if (cliAvailable == true) ...[
                      FilledButton.icon(
                        onPressed: busy
                            ? null
                            : () => connect(deviceCode: false),
                        icon: Icon(
                          configured
                              ? CrabforgeSymbols.sync
                              : CrabforgeSymbols.login,
                        ),
                        label: Text(
                          configured
                              ? strings.readModels
                              : strings.chatgptConnect,
                        ),
                      ),
                      if (!configured)
                        TextButton(
                          onPressed: busy
                              ? null
                              : () => connect(deviceCode: true),
                          child: Text(strings.chatgptUseDeviceCode),
                        ),
                    ],
                  ] else ...[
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
                              await api.cancelChatgptLogin();
                              if (mounted) setState(clearAuthorization);
                            }),
                      child: Text(strings.cancel),
                    ),
                  ],
                  if (!waiting && cliAvailable == true && configured)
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
                      child: Text(
                        widget.antigravity
                            ? strings.agyDisconnectProfile
                            : strings.chatgptDisconnect,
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
