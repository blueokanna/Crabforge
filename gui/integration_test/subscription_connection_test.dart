import 'dart:convert';
import 'dart:io';
import 'dart:ui' as ui;

import 'package:crabforge/collection_view.dart';
import 'package:crabforge/l10n/app_localizations.dart';
import 'package:crabforge/main.dart';
import 'package:crabforge/native_plugin_registry.dart';
import 'package:crabforge/src/rust/api.dart' as api;
import 'package:crabforge/subscription_connection.dart';
import 'package:crabforge/subscription_plugins.dart';
import 'package:crabforge/subscription_usage.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';

import 'desktop_widgets.dart';

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();
  testDesktopWidgets('Existing Codex login and bundled plugin catalog', (
    tester,
  ) async {
    final home = Directory(Platform.environment['CRABFORGE_HOME'] ?? '');
    if (!home.isAbsolute ||
        !home.uri.pathSegments.any(
          (s) => s.startsWith('crabforge-gui-test-'),
        ) ||
        (await home.exists() && !await home.list().isEmpty)) {
      throw StateError(
        'An empty, isolated crabforge-gui-test-* directory is required.',
      );
    }
    final dispatcher = tester.binding.platformDispatcher;
    addTearDown(dispatcher.clearLocalesTestValue);
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(1360, 940);
    dispatcher.localesTestValue = [const Locale('zh')];
    final capture = GlobalKey();
    await tester.pumpWidget(
      RepaintBoundary(key: capture, child: const CrabforgeApp()),
    );
    Future<void> waitFor(Finder finder) async {
      final deadline = DateTime.now().add(const Duration(seconds: 80));
      while (finder.evaluate().isEmpty && DateTime.now().isBefore(deadline)) {
        await tester.pump(const Duration(milliseconds: 80));
      }
      expect(finder, findsWidgets);
    }

    Future<void> screenshot(String name) async {
      final destination = Platform.environment['CRABFORGE_LAYOUT_CAPTURES'];
      if (destination == null) return;
      await tester.pumpAndSettle();
      final image =
          await (capture.currentContext!.findRenderObject()!
                  as RenderRepaintBoundary)
              .toImage();
      try {
        final bytes = (await image.toByteData(format: ui.ImageByteFormat.png))!;
        final file = File('$destination/$name.png');
        await file.parent.create(recursive: true);
        await file.writeAsBytes(
          bytes.buffer.asUint8List(bytes.offsetInBytes, bytes.lengthInBytes),
        );
      } finally {
        image.dispose();
      }
    }

    final zh = lookupAppLocalizations(const Locale('zh'));
    final addProvider = find.widgetWithText(FilledButton, zh.addProvider);
    await waitFor(addProvider);
    expect(find.byType(SubscriptionConnection), findsNothing);
    await tester.tap(addProvider);
    await waitFor(find.text(zh.nativePluginRegistry));
    if (Platform.environment['CRABFORGE_TEST_CODEX'] == '1') {
      await waitFor(find.text(zh.codexLocalAdd));
      await screenshot('subscriptions-zh');
      dispatcher.localesTestValue = [const Locale('en')];
      await screenshot('subscriptions-en');
      dispatcher.localesTestValue = [const Locale('zh')];
      await tester.pumpAndSettle();
      await tester.tap(find.text(zh.codexLocalAdd));
      await waitFor(find.text(zh.disconnect));
      final config = jsonDecode(await api.configuration());
      final provider = (config['providers'] as List).singleWhere(
        (p) => p['codex_subscription'] == true,
      );
      expect(provider['models'], isNotEmpty);
      final usage = find.descendant(
        of: find.byType(SubscriptionConnection),
        matching: find.text(zh.subscriptionUsage),
      );
      await waitFor(usage);
      await tester.pumpAndSettle();
      await tester.tap(usage);
      final dialog = find.byType(SubscriptionUsageDialog);
      await waitFor(dialog);
      final loading = find.descendant(
        of: dialog,
        matching: find.byType(CircularProgressIndicator),
      );
      final deadline = DateTime.now().add(const Duration(seconds: 65));
      while (loading.evaluate().isNotEmpty &&
          DateTime.now().isBefore(deadline)) {
        await tester.pump(const Duration(milliseconds: 80));
      }
      expect(loading, findsNothing, reason: 'Codex usage read timed out');
      expect(
        find.descendant(
          of: dialog,
          matching: find.text(zh.subscriptionQuotaUnknown),
        ),
        findsNothing,
        reason: 'Codex login succeeded but the usage read failed',
      );
      expect(
        find.descendant(of: dialog, matching: find.byType(EditorCollection)),
        findsOneWidget,
        reason: 'Codex returned no quota windows',
      );
      final close = MaterialLocalizations.of(tester.element(dialog))
          .closeButtonLabel;
      await tester.tap(find.descendant(of: dialog, matching: find.text(close)));
      await tester.pumpAndSettle();
      await tester.tap(find.text(zh.disconnect));
      await waitFor(find.text(zh.codexLocalAdd));
      expect(
        jsonDecode(await api.localChatgptStatus())['disconnected'],
        isTrue,
      );
    }
    if (Platform.environment['CRABFORGE_TEST_PLUGINS'] == '1') {
      await tester.ensureVisible(find.text(zh.nativePluginRegistry));
      await tester.pumpAndSettle();
      await tester.tap(find.text(zh.nativePluginRegistry));
      await waitFor(find.byType(NativePluginRegistry));
      await waitFor(find.text('WorkBuddy'));
      await screenshot('plugins-zh');
      dispatcher.localesTestValue = [const Locale('en')];
      await screenshot('plugins-en');
      final query = find.descendant(
        of: find.byType(NativePluginRegistry),
        matching: find.byType(TextField),
      );
      for (final name in [
        'WorkBuddy',
        'ZCode',
        'Qoder',
        'Trae',
        'Kiro',
        'OpenCode Zen Free',
      ]) {
        await tester.enterText(query, name);
        await tester.pumpAndSettle();
        expect(find.widgetWithText(Card, name), findsOneWidget);
      }
      if (Platform.environment['CRABFORGE_TEST_ZEN'] == '1') {
        final en = lookupAppLocalizations(const Locale('en'));
        await tester.tap(find.text(en.installPlugin));
        await tester.pumpAndSettle();
        await tester.tap(find.text(en.pluginVerifiedBundle));
        final install = find.byWidgetPredicate(
          (widget) =>
              widget is FilledButton &&
              widget.onPressed != null &&
              widget.child is Text &&
              (widget.child as Text).data == en.installPlugin,
        );
        await waitFor(install);
        await tester.tap(install);
        final accounts = find.byType(SubscriptionPluginAccounts);
        final sync = find.descendant(
          of: accounts,
          matching: find.text(en.readModels),
        );
        await waitFor(accounts);
        final loading = find.descendant(
          of: accounts,
          matching: find.byType(LinearProgressIndicator),
        );
        final inspected = DateTime.now().add(const Duration(seconds: 60));
        while (loading.evaluate().isNotEmpty &&
            DateTime.now().isBefore(inspected)) {
          await tester.pump(const Duration(milliseconds: 80));
        }
        expect(
          loading,
          findsNothing,
          reason: 'Zen account inspection timed out',
        );
        expect(sync, findsOneWidget, reason: 'No connected Zen account');
        await tester.pumpAndSettle(
          const Duration(milliseconds: 80),
          EnginePhase.sendSemanticsUpdate,
          const Duration(seconds: 5),
        );
        await tester.tap(sync);
        final deadline = DateTime.now().add(const Duration(seconds: 65));
        while (accounts.evaluate().isNotEmpty &&
            DateTime.now().isBefore(deadline)) {
          await tester.pump(const Duration(milliseconds: 80));
        }
        expect(accounts, findsNothing);
        final config = jsonDecode(await api.configuration());
        final provider = (config['providers'] as List).singleWhere(
          (p) => p['subscription_plugin'] == 'opencode-zen-free',
        );
        final models = provider['models'] as List;
        expect(models, isNotEmpty);
        expect(models, everyElement(startsWith('opencode/')));
        debugPrint('Persisted ${models.length} OpenCode Zen Free models');
      }
    }
  });
}
