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
    this.onUsage,
  });

  final VoidCallback? onUsage;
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
  String? executable;
  bool linked = false;
  bool localAvailable = false;
  bool checkFailed = false;
  bool checkingAccount = false;
  String? plan;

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
    final expected = revision;
    String? path;
    try {
      path = await api.desktopClientExecutable(client: client);
      if (!mounted || expected != revision) return;
      final checkProfile =
          !widget.antigravity && (path != null || widget.configured || linked);
      if (checkProfile) {
        setState(() {
          executable = path;
          cliAvailable = path != null;
          checkingAccount = true;
        });
        if (await read(api.pollChatgptLogin, expected)) {
          if (mounted && revision == expected) {
            setState(() => checkingAccount = false);
            schedulePoll();
          }
          return;
        }
      }
      final local = checkProfile
          ? jsonDecode(await api.localChatgptStatus()) as Map<String, dynamic>
          : null;
      if (!mounted || expected != revision) return;
      setState(() {
        executable = path;
        cliAvailable = path != null;
        checkingAccount = false;
        checkFailed = local?['failed'] == true;
        localAvailable = local?['available'] == true;
        plan = local?['plan'] as String?;
        linked = local?['linked'] == true;
        if (local?['disconnected'] == true) connected = false;
      });
    } catch (failure) {
      if (!mounted || expected != revision) return;
      setState(() {
        executable = path;
        cliAvailable = path != null;
        localAvailable = false;
        checkingAccount = false;
        checkFailed = true;
        error = backendError(failure);
      });
    }
  }

  @override
  void dispose() {
    poll?.cancel();
    super.dispose();
  }

  Future<bool> read(Future<String> Function() request, int expected) async {
    final refresh = widget.onConnected;
    final result = jsonDecode(await request()) as Map<String, dynamic>;
    if (!mounted || revision != expected) {
      if (result.isEmpty) await refresh();
      return false;
    }
    if (result['idle'] == true) {
      if (waiting) setState(clearAuthorization);
      return false;
    }
    final deviceCode = result['code'] as String?;
    final authorization = result['browser'] == true || deviceCode != null;
    if (authorization) {
      final verification = result['url'] as String?;
      if (deviceCode != null && verification == null) {
        await api.cancelChatgptLogin();
        throw StateError('Codex did not supply a verification address');
      }
      setState(() {
        browser = result['browser'] == true;
        url = verification;
        code = deviceCode;
      });
      return true;
    }
    await finish();
    return false;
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

  Future<void> addExisting() => action(() async {
    await api.useLocalChatgpt();
    if (!mounted) return;
    linked = true;
    await finish();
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
    final offerLocal = localAvailable && (!configured || !linked);
    final showLocal = offerLocal || linked;
    final status = switch (cliAvailable) {
      false => strings.clientNotDetected,
      true when showLocal && localAvailable => [
        linked && configured
            ? strings.codexLocalLinked
            : strings.codexLocalFound,
        ?plan,
      ].join(' · '),
      _ => strings.clientCliReady,
    };
    final help = switch (cliAvailable) {
      _ when widget.antigravity => strings.antigravitySubscriptionHelp,
      _ when checkingAccount => strings.chatgptSubscriptionHelp,
      true when checkFailed && (linked || !configured) =>
        strings.codexLocalCheckFailed,
      true when linked && !localAvailable => strings.codexLocalUnavailable,
      true when showLocal => strings.codexLocalHelp,
      true when configured => strings.chatgptConnected,
      true when !waiting => strings.codexLocalMissing,
      _ => strings.chatgptSubscriptionHelp,
    };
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
                          Tooltip(
                            message: executable ?? '',
                            child: Text(
                              status,
                              style: theme.textTheme.labelMedium?.copyWith(
                                color: cliAvailable!
                                    ? colors.primary
                                    : colors.onSurfaceVariant,
                              ),
                            ),
                          ),
                      ],
                    ),
                  ),
                  if (cliAvailable == true && !waiting && !checkingAccount)
                    IconButton(
                      tooltip: strings.reload,
                      onPressed: busy ? null : retryDetection,
                      icon: const Icon(CrabforgeSymbols.refresh),
                    ),
                ],
              ),
              const SizedBox(height: MaterialSpacing.medium),
              Text(
                help,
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
                    Expanded(child: SelectableText(url ?? '')),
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
              if (busy ||
                  checkingAccount ||
                  (cliAvailable == null && error == null))
                const Padding(
                  padding: EdgeInsets.only(top: MaterialSpacing.medium),
                  child: LinearProgressIndicator(),
                ),
              const SizedBox(height: MaterialSpacing.large),
              Wrap(
                spacing: MaterialSpacing.small,
                runSpacing: MaterialSpacing.compact,
                children: [
                  if (!waiting && !checkingAccount) ...[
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
                      if (offerLocal)
                        FilledButton.icon(
                          onPressed: busy ? null : addExisting,
                          icon: const Icon(CrabforgeSymbols.add),
                          label: Text(strings.codexLocalAdd),
                        ),
                      if (configured && widget.onUsage != null)
                        FilledButton.tonalIcon(
                          onPressed: busy ? null : widget.onUsage,
                          icon: const Icon(CrabforgeSymbols.timeline),
                          label: Text(strings.subscriptionUsage),
                        ),
                      if (offerLocal && !configured)
                        FilledButton.tonal(
                          onPressed: busy
                              ? null
                              : () => connect(deviceCode: false),
                          child: Text(strings.chatgptConnect),
                        )
                      else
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
                  ] else if (waiting) ...[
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
                  if (!waiting &&
                      !checkingAccount &&
                      (linked || (cliAvailable == true && configured)))
                    TextButton(
                      onPressed: busy
                          ? null
                          : () => action(() async {
                              if (widget.antigravity) {
                                await api.disconnectAntigravity();
                              } else {
                                await api.disconnectChatgpt();
                              }
                              if (!mounted) return;
                              setState(() {
                                connected = false;
                                linked = false;
                              });
                              await checkCli();
                            }),
                      child: Text(
                        widget.antigravity
                            ? strings.agyDisconnectProfile
                            : linked
                            ? strings.disconnect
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
