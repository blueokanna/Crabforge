import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:crabforge/collection_view.dart';
import 'package:crabforge/l10n/app_localizations.dart';
import 'package:crabforge/native_plugin_registry.dart';
import 'package:crabforge/src/rust/frb_generated.dart';
import 'package:crabforge/subscription_connection.dart';
import 'package:crabforge/subscription_plugins.dart';
import 'package:crabforge/subscription_usage.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

class _LocalCodex implements RustLibApi {
  String pendingAuthorization = '{"idle":true}';
  Future<String>? authorizationResult;

  @override
  Future<String> crateApiPollChatgptLogin() =>
      authorizationResult ?? Future.value(pendingAuthorization);
  bool linked = false;
  bool available = true;
  String? executable = 'codex.exe';

  @override
  Future<String?> crateApiDesktopClientExecutable({
    required String client,
  }) async => executable;

  @override
  Future<String> crateApiLocalChatgptStatus() async =>
      '{"available":$available,"linked":$linked,"disconnected":${!linked}}';

  @override
  Future<void> crateApiUseLocalChatgpt() async => linked = true;

  @override
  Future<void> crateApiDisconnectChatgpt() async => linked = false;

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

class _Registry implements RustLibApi {
  List<String>? passed;
  int refreshes = 0;

  @override
  Future<String> crateApiSubscriptionPluginAccounts({
    required String plugin,
  }) async {
    expect(plugin, 'opencode-zen-free');
    return '[{"id":"main","status":{"connected":true,"models":["opencode/test"]}}]';
  }

  @override
  Future<void> crateApiRefreshProviderCatalog({required String id}) async {
    expect(id, 'zen-provider');
    if (++refreshes == 1) throw StateError('catalog unavailable');
  }

  final digest = 'a' * 64;

  @override
  Future<String> crateApiNativePluginRegistry({required String index}) async =>
      jsonEncode({
        'os': 'windows',
        'arch': 'x86_64',
        'packages': [
          for (final id in ['qoder', 'zcode'])
            {
              'name': id,
              'id': id,
              'version': '1.0.0',
              'description': 'test',
              'language': 'zig',
              'requires_runtime': id != 'zcode',
              'artifacts': [
                {'os': 'windows', 'arch': 'x86_64', 'sha256': digest},
              ],
            },
        ],
      });

  @override
  Future<String?> crateApiNativePluginRuntime({required String id}) async =>
      'qoder.exe';

  @override
  Future<void> crateApiInstallNativePlugin({
    required String index,
    required String id,
    required String sha256,
    String? runtime,
    required List<String> environment,
  }) async {
    expect(sha256, digest);
    expect(runtime, id == 'zcode' ? null : 'qoder.exe');
    passed = environment;
  }

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

void main() {
  testWidgets(
    'connected Zen accounts can retry catalog sync without signing in',
    (tester) async {
      final registry = _Registry();
      RustLib.initMock(api: registry);
      addTearDown(RustLib.dispose);
      var changes = 0;
      await tester.pumpWidget(
        MaterialApp(
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          supportedLocales: AppLocalizations.supportedLocales,
          locale: const Locale('en'),
          home: Scaffold(
            body: Builder(
              builder: (context) => TextButton(
                onPressed: () => showDialog<void>(
                  context: context,
                  builder: (_) => SubscriptionPluginAccounts(
                    plugin: 'opencode-zen-free',
                    provider: 'zen-provider',
                    onChanged: () async => changes++,
                  ),
                ),
                child: const Text('accounts'),
              ),
            ),
          ),
        ),
      );
      await tester.tap(find.text('accounts'));
      await tester.pumpAndSettle();
      final strings = lookupAppLocalizations(const Locale('en'));
      expect(find.text('Models · 1'), findsOneWidget);
      expect(find.text(strings.subscriptionQuotaUnknown), findsNothing);
      await tester.tap(find.text(strings.readModels));
      await tester.pumpAndSettle();
      expect(find.textContaining('catalog unavailable'), findsOneWidget);
      expect(changes, 0);
      await tester.tap(find.text(strings.readModels));
      await tester.pumpAndSettle();
      expect(changes, 1);
      expect(find.byType(SubscriptionPluginAccounts), findsNothing);
    },
  );

  for (final id in ['qoder', 'zcode']) {
    testWidgets(
      'registry requires explicit approval and passes only selected variables for $id',
      (tester) async {
        final registry = _Registry();
        RustLib.initMock(api: registry);
        addTearDown(RustLib.dispose);
        tester.view.devicePixelRatio = 1;
        tester.view.physicalSize = Size(id == 'zcode' ? 480 : 1080, 850);
        addTearDown(tester.view.resetDevicePixelRatio);
        addTearDown(tester.view.resetPhysicalSize);
        final strings = lookupAppLocalizations(const Locale('en'));
        String? installed;
        await tester.pumpWidget(
          MaterialApp(
            localizationsDelegates: AppLocalizations.localizationsDelegates,
            supportedLocales: AppLocalizations.supportedLocales,
            locale: const Locale('en'),
            home: Scaffold(
              body: Builder(
                builder: (context) => TextButton(
                  onPressed: () async {
                    installed = await showDialog<String>(
                      context: context,
                      builder: (_) => const NativePluginRegistry(
                        initialDirectory: 'test',
                        initialIndex: 'bundled',
                      ),
                    );
                  },
                  child: const Text('browse'),
                ),
              ),
            ),
          ),
        );
        await tester.tap(find.text('browse'));
        await tester.pumpAndSettle();
        await tester.enterText(find.byType(TextField), id);
        await tester.pumpAndSettle();
        await tester.tap(find.text(strings.installPlugin));
        await tester.pumpAndSettle();
        final action = find
            .widgetWithText(FilledButton, strings.installPlugin)
            .last;
        expect(tester.widget<FilledButton>(action).onPressed, isNull);
        await tester.tap(find.text(strings.pluginVerifiedBundle));
        await tester.pumpAndSettle();
        if (id == 'zcode') {
          expect(tester.widget<FilledButton>(action).onPressed, isNull);
          await tester.tap(find.text('ZAI_API_KEY'));
          await tester.pumpAndSettle();
          await tester.tap(find.text('ZHIPU_API_KEY'));
        } else {
          expect(
            tester
                .widget<CheckboxListTile>(
                  find.widgetWithText(
                    CheckboxListTile,
                    strings.pluginLocalProfile,
                  ),
                )
                .value,
            isFalse,
          );
          await tester.tap(find.text(strings.pluginLocalProfile));
        }
        await tester.pumpAndSettle();
        await tester.tap(action);
        await tester.pumpAndSettle();
        expect(installed, id);
        expect(
          registry.passed,
          id == 'zcode'
              ? ['ZCODE_MODEL', 'ZHIPU_API_KEY']
              : Platform.isWindows
              ? ['USERPROFILE', 'APPDATA', 'LOCALAPPDATA']
              : ['HOME'],
        );
      },
    );
  }
  testWidgets(
    'detects and explicitly links Codex, then disconnects without hiding the local account',
    (tester) async {
      final local = _LocalCodex();
      RustLib.initMock(api: local);
      addTearDown(RustLib.dispose);
      var reloads = 0;
      var usage = 0;
      await tester.pumpWidget(
        MaterialApp(
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          supportedLocales: AppLocalizations.supportedLocales,
          locale: const Locale('zh'),
          home: Scaffold(
            body: SizedBox(
              width: 420,
              child: SubscriptionConnection(
                configured: true,
                onConnected: () async => reloads++,
                onUsage: () => usage++,
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();
      expect(local.linked, isFalse);
      expect(find.text('连接 ChatGPT'), findsOneWidget);
      await tester.tap(find.text('添加已有订阅'));
      await tester.pumpAndSettle();
      expect(local.linked, isTrue);
      expect(reloads, 1);
      expect(find.text('退出登录'), findsNothing);
      await tester.tap(find.text('订阅用量'));
      expect(usage, 1);
      await tester.tap(find.text('断开'));
      await tester.pumpAndSettle();
      expect(local.linked, isFalse);
      expect(find.text('添加已有订阅'), findsOneWidget);
      local.available = false;
      await tester.tap(find.byTooltip('重新加载'));
      await tester.pumpAndSettle();
      expect(find.text('添加已有订阅'), findsNothing);
      expect(find.text('使用设备码'), findsOneWidget);
    },
  );

  testWidgets('a linked Codex account can be disconnected after CLI removal', (
    tester,
  ) async {
    final local = _LocalCodex()
      ..linked = true
      ..available = false
      ..executable = null;
    RustLib.initMock(api: local);
    addTearDown(RustLib.dispose);
    await tester.pumpWidget(
      MaterialApp(
        localizationsDelegates: AppLocalizations.localizationsDelegates,
        supportedLocales: AppLocalizations.supportedLocales,
        locale: const Locale('en'),
        home: Scaffold(
          body: SubscriptionConnection(
            configured: true,
            onConnected: () async {},
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.text('CLI not detected'), findsOneWidget);
    await tester.tap(find.text('Disconnect'));
    await tester.pumpAndSettle();
    expect(local.linked, isFalse);
    expect(find.text('Disconnect'), findsNothing);
  });

  testWidgets('Codex restores an in-progress device authorization', (
    tester,
  ) async {
    final local = _LocalCodex()
      ..pendingAuthorization =
          '{"url":"https://auth.openai.com/device","code":"ABCD-1234"}';
    RustLib.initMock(api: local);
    addTearDown(RustLib.dispose);
    var connected = 0;
    await tester.pumpWidget(
      MaterialApp(
        localizationsDelegates: AppLocalizations.localizationsDelegates,
        home: Scaffold(
          body: SubscriptionConnection(
            configured: false,
            onConnected: () async => connected++,
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.text('ABCD-1234'), findsOneWidget);
    expect(connected, 0);
    local.pendingAuthorization = '{}';
    await tester.pump(const Duration(seconds: 2));
    await tester.pumpAndSettle();
    expect(find.text('ABCD-1234'), findsNothing);
    expect(connected, 1);
  });

  testWidgets('Codex publishes a completed login after leaving the catalog', (
    tester,
  ) async {
    final authorization = Completer<String>();
    RustLib.initMock(
      api: _LocalCodex()..authorizationResult = authorization.future,
    );
    addTearDown(RustLib.dispose);
    var connected = 0;
    await tester.pumpWidget(
      MaterialApp(
        localizationsDelegates: AppLocalizations.localizationsDelegates,
        home: Scaffold(
          body: SubscriptionConnection(
            configured: false,
            onConnected: () async => connected++,
          ),
        ),
      ),
    );
    await tester.pump();
    expect(find.byType(LinearProgressIndicator), findsOneWidget);
    await tester.pumpWidget(const SizedBox.shrink());
    authorization.complete('{}');
    await tester.pumpAndSettle();
    expect(connected, 1);
    expect(tester.takeException(), isNull);
  });

  testWidgets(
    'quota refresh recovers in place without a second in-flight read',
    (tester) async {
      final strings = lookupAppLocalizations(const Locale('en'));
      final retry = Completer<String>();
      var reads = 0;
      await tester.pumpWidget(
        MaterialApp(
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          home: CollectionLayout(
            grid: false,
            toggle: null,
            child: SubscriptionUsageDialog(
              provider: 'Codex',
              read: () async {
                if (++reads == 1) throw StateError('usage unavailable');
                return retry.future;
              },
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();
      expect(find.text('Codex'), findsOneWidget);
      expect(find.text(strings.subscriptionQuotaUnknown), findsOneWidget);
      expect(find.textContaining('usage unavailable'), findsOneWidget);
      final refresh = find.text(strings.usageRefresh);
      await tester.tap(refresh);
      await tester.pump();
      expect(find.textContaining('usage unavailable'), findsNothing);
      expect(find.byType(CircularProgressIndicator), findsOneWidget);
      await tester.tap(refresh);
      await tester.pump();
      expect(reads, 2);
      retry.complete('{"windows":[{"name":"5 hours","used_percent":42}]}');
      await tester.pumpAndSettle();
      expect(find.text('42% used'), findsOneWidget);
      expect(find.text(strings.subscriptionQuotaUnknown), findsNothing);
    },
  );

  for (final width in [560.0, 1200.0]) {
    testWidgets('displays usage in both layouts at $width', (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = Size(width, 640);
      addTearDown(tester.view.resetDevicePixelRatio);
      addTearDown(tester.view.resetPhysicalSize);
      final grid = ValueNotifier(false);
      addTearDown(grid.dispose);
      final read = Completer<String>();
      var reads = 0;
      await tester.pumpWidget(
        MaterialApp(
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          supportedLocales: AppLocalizations.supportedLocales,
          locale: const Locale('en'),
          builder: (_, child) => ValueListenableBuilder(
            valueListenable: grid,
            builder: (_, value, _) => CollectionLayout(
              grid: value,
              toggle: () => grid.value = !value,
              child: child!,
            ),
          ),
          home: Builder(
            builder: (context) => TextButton(
              onPressed: () => showDialog<void>(
                context: context,
                builder: (_) => SubscriptionUsageDialog(
                  provider: 'fixture',
                  read: () {
                    reads++;
                    return read.future;
                  },
                ),
              ),
              child: const Text('Open usage'),
            ),
          ),
        ),
      );
      await tester.tap(find.text('Open usage'));
      await tester.pump();
      expect(find.byType(CircularProgressIndicator), findsOneWidget);
      read.complete('''{"plan":"Fixture Plan","windows":[
        {"name":"5 hours","used_percent":42,"resets_at":"2026-11-29T10:00:00Z"},
        {"name":"Purchased credits","balance":4.5,"unit":"USD","aside":true},
        {"name":"API #1 · Allowance","used":9,"limit":null,"unit":"credits"},
        {"name":"API #2 · Unavailable"}
      ]}''');
      await tester.pumpAndSettle();
      expect(find.byType(ListView), findsOneWidget);
      expect(find.text('fixture · Fixture Plan'), findsOneWidget);
      expect(find.text('42% used'), findsOneWidget);
      expect(find.text('Remaining balance: 4.5 USD'), findsOneWidget);
      expect(find.text('9 credits used'), findsOneWidget);
      expect(find.byType(LinearProgressIndicator), findsOneWidget);
      await tester.drag(find.byType(ListView), const Offset(0, -240));
      await tester.pumpAndSettle();
      expect(find.text('API #2 · Remaining quota unavailable'), findsOneWidget);
      await tester.drag(find.byType(ListView), const Offset(0, 240));
      await tester.pumpAndSettle();
      await tester.tap(find.byTooltip('Grid view'));
      await tester.pumpAndSettle();
      expect(find.byType(GridView), findsOneWidget);
      expect(find.text('42% used'), findsOneWidget);
      expect(reads, 1);
      expect(tester.takeException(), isNull);
      await tester.tap(find.text('Close'));
      await tester.pumpAndSettle();
      expect(find.byType(SubscriptionUsageDialog), findsNothing);
    });
  }
}
