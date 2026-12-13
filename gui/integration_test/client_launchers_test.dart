import 'dart:io';

import 'package:crabforge/appearance.dart';
import 'package:crabforge/l10n/app_localizations.dart';
import 'package:crabforge/local_clients.dart';
import 'package:crabforge/native_library.dart';
import 'package:crabforge/src/rust/frb_generated.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';

import 'desktop_widgets.dart';

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();
  testDesktopWidgets('Discovery and launch commands use the same client IDs', (
    tester,
  ) async {
    final home = Directory(Platform.environment['CRABFORGE_HOME'] ?? '');
    if (!Platform.isWindows ||
        !home.uri.pathSegments.any(
          (s) => s.startsWith('crabforge-gui-test-'),
        ) ||
        Directory(Platform.environment['USERPROFILE'] ?? '').uri != home.uri) {
      throw StateError('Use an isolated Windows profile');
    }
    final bin = Directory('${home.path}/.local/bin')
      ..createSync(recursive: true);
    // Discovery only checks the installation. No program should run here.
    for (final name in ['pi', 'omp', 'mimo', 'agy', 'prime-agent', 'gemini']) {
      final file = File('${bin.path}/$name.exe')..createSync(exclusive: true);
      addTearDown(file.delete);
    }
    await RustLib.init(externalLibrary: bundledNativeLibrary());
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(540, 760);
    await tester.pumpWidget(
      MaterialApp(
        theme: workspaceTheme(Brightness.light, WorkspaceFont.googleSans),
        localizationsDelegates: AppLocalizations.localizationsDelegates,
        home: const Scaffold(
          body: QuickClientSetup(
            providers: {},
            models: ["work/team's model"],
            root: 'http://127.0.0.1:3330',
            canAdd: false,
            running: true,
            fixedPort: true,
          ),
        ),
      ),
    );
    final messenger = tester.binding.defaultBinaryMessenger;
    String? copied;
    messenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
      if (call.method == 'Clipboard.setData') {
        copied = call.arguments['text'] as String;
      }
      return null;
    });
    addTearDown(
      () => messenger.setMockMethodCallHandler(SystemChannels.platform, null),
    );
    for (final id in [
      'agy',
      'gemini',
      'pi',
      'omp',
      'mimocode',
      'prime-agent',
    ]) {
      if (id == 'mimocode') tester.view.physicalSize = const Size(1280, 800);
      final button = find.byKey(ValueKey('launch-$id'));
      final deadline = DateTime.now().add(const Duration(seconds: 15));
      while (button.evaluate().isEmpty && DateTime.now().isBefore(deadline)) {
        await tester.pump(const Duration(milliseconds: 50));
      }
      expect(button, findsOneWidget);
      await tester.pumpAndSettle();
      await tester.ensureVisible(button);
      await tester.pumpAndSettle();
      copied = null;
      await tester.tap(button.hitTestable());
      await tester.pumpAndSettle();
      expect(copied, endsWith(" agent $id 'work/team''s model'"));
      expect(copied, isNot(contains(r'$env:')));
      expect(copied, isNot(contains('sk-forge-')));
      ScaffoldMessenger.of(tester.element(button)).removeCurrentSnackBar();
    }
  });
}
