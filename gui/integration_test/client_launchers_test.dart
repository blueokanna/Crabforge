import 'dart:convert';
import 'dart:io';

import 'package:crabforge/appearance.dart';
import 'package:crabforge/l10n/app_localizations.dart';
import 'package:crabforge/local_clients.dart';
import 'package:crabforge/native_library.dart';
import 'package:crabforge/src/rust/frb_generated.dart';
import 'package:file_selector_platform_interface/file_selector_platform_interface.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';

import 'desktop_widgets.dart';

class _ProfilePicker extends FileSelectorPlatform {
  _ProfilePicker(this.file);
  final File file;

  @override
  Future<XFile?> openFile({
    List<XTypeGroup>? acceptedTypeGroups,
    String? initialDirectory,
    String? confirmButtonText,
  }) async => XFile(file.path);
}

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
    for (final client in ['grok', 'qwen']) {
      final variable = '${client.toUpperCase()}_HOME';
      if (Directory(Platform.environment[variable] ?? '').uri !=
          Directory('${home.path}/$client').uri) {
        throw StateError('Use an isolated $variable');
      }
    }
    final bin = Directory('${home.path}/.local/bin')
      ..createSync(recursive: true);
    final settings = File('${home.path}/settings.json')
      ..createSync(exclusive: true)
      ..writeAsStringSync('''{
        "listen":"127.0.0.1:3330", "providers":[{
          "id":"work", "models":["team's model"],
          "endpoints":{"chat":"http://127.0.0.1:1/v1"},
          "model_reasoning_levels":{"team's model":["low","high"]}
        }]
      }''');
    addTearDown(settings.delete);
    // Antigravity editors also install an agy launcher. Discovery requires
    // a working CLI version probe before offering the launch command.
    final source = File('${home.path}/agy.rs')
      ..writeAsStringSync(r'''
fn main() {
    assert!(std::env::args().skip(1).eq(["--version"]));
    assert!(std::env::var_os("CRABFORGE_HOME").is_none());
    println!("agy 1.5.30");
}
''');
    addTearDown(source.delete);
    final agy = File('${bin.path}/agy.exe');
    final build = await Process.run('rustc', [
      source.path,
      '-o',
      agy.path,
    ], workingDirectory: home.path);
    expect(build.exitCode, 0, reason: build.stderr.toString());
    addTearDown(agy.delete);
    for (final name in ['pi', 'omp', 'mimo', 'prime-agent', 'gemini']) {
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
    final subagent = find.byKey(const ValueKey('agy-subagent'));
    final tools = find.byKey(const ValueKey('agy-fast-tools'));
    expect(tester.widget<SwitchListTile>(tools).value, isFalse);
    final cli = File(
      '${File(Platform.resolvedExecutable).parent.path}/crabforge-cli.exe',
    );
    if (Platform.environment['GITHUB_ACTIONS'] == 'true') {
      expect(cli.existsSync(), isTrue, reason: 'Missing bundled CLI');
    }
    if (cli.existsSync()) {
      final manifest = File(
        '${home.path}/.gemini/config/plugins/fast-tools/plugin.json',
      );
      for (final on in [true, false]) {
        await tester.ensureVisible(tools);
        await tester.pumpAndSettle();
        await tester.tap(tools.hitTestable());
        final until = DateTime.now().add(const Duration(seconds: 15));
        while (tester.widget<SwitchListTile>(tools).value != on &&
            DateTime.now().isBefore(until)) {
          await tester.pump(const Duration(milliseconds: 50));
        }
        expect(tester.widget<SwitchListTile>(tools).value, on);
        expect(manifest.existsSync(), on);
        if (on) {
          final mcp = File('${manifest.parent.path}/mcp_config.json');
          final plugin = jsonDecode(mcp.readAsStringSync());
          final server = plugin['mcpServers']['fast'];
          expect(
            FileSystemEntity.identicalSync(server['command'], cli.path),
            isTrue,
          );
          expect(server['args'], ['fast-tools', 'mcp']);
          expect(server['tools'], hasLength(4));
        }
      }
    }
    final labels = AppLocalizations.of(tester.element(subagent));
    final shared = File('${home.path}/.gemini/config/config.json');
    shared.parent.createSync(recursive: true);
    shared.createSync(exclusive: true);
    const gateway = '{"gateway":{"url":"http://127.0.0.1:1/shared"}}';
    shared.writeAsStringSync(gateway);
    final accounts = find.text(labels.accountUsage);
    await tester.ensureVisible(accounts);
    await tester.pumpAndSettle();
    await tester.tap(accounts.hitTestable());
    final refresh = find.text(labels.usageRefresh);
    final until = DateTime.now().add(const Duration(seconds: 15));
    while (refresh.evaluate().isEmpty && DateTime.now().isBefore(until)) {
      await tester.pump(const Duration(milliseconds: 50));
    }
    await tester.pumpAndSettle();
    await tester.tap(refresh.hitTestable());
    final notice = find.text(labels.agySharedGateway);
    while (notice.evaluate().isEmpty && DateTime.now().isBefore(until)) {
      await tester.pump(const Duration(milliseconds: 50));
    }
    expect(notice, findsOneWidget);
    expect(shared.readAsStringSync(), gateway);
    shared.deleteSync();
    Navigator.pop(tester.element(notice));
    await tester.pumpAndSettle();
    for (final id in ["work/team's model", '']) {
      tester.view.physicalSize = id.isEmpty
          ? const Size(1280, 800)
          : const Size(540, 760);
      await tester.pumpAndSettle();
      await tester.ensureVisible(subagent);
      await tester.pumpAndSettle();
      await tester.tap(subagent.hitTestable());
      await tester.pumpAndSettle();
      final label = id.isEmpty ? labels.agyRequestedModel : id;
      await tester.tap(find.widgetWithText(ListTile, label).last);
      final deadline = DateTime.now().add(const Duration(seconds: 15));
      final selected = find.descendant(
        of: subagent,
        matching: find.text(label),
      );
      while (selected.evaluate().isEmpty && DateTime.now().isBefore(deadline)) {
        await tester.pump(const Duration(milliseconds: 50));
      }
      expect(selected, findsOneWidget);
      await tester.pumpAndSettle();
      final config = jsonDecode(settings.readAsStringSync());
      expect(config['agy_subagent'] ?? '', id);
      expect(config['providers'].single['id'], 'work');
      expect(File('${home.path}/agy-gateway.json').existsSync(), isFalse);
    }
    // An edit in another instance takes precedence over the dialog's old value.
    final elsewhere = jsonDecode(settings.readAsStringSync());
    elsewhere['agy_subagent'] = 'work/external';
    elsewhere['providers'].single['models'].add('external');
    final newer = jsonEncode(elsewhere);
    settings.writeAsStringSync(newer);
    await tester.ensureVisible(subagent);
    await tester.pumpAndSettle();
    await tester.tap(subagent.hitTestable());
    await tester.pumpAndSettle();
    await tester.tap(find.widgetWithText(ListTile, "work/team's model").last);
    final changed = find.text(labels.hookBackupChanged);
    final deadline = DateTime.now().add(const Duration(seconds: 15));
    while (changed.evaluate().isEmpty && DateTime.now().isBefore(deadline)) {
      await tester.pump(const Duration(milliseconds: 50));
    }
    expect(changed, findsOneWidget);
    expect(settings.readAsStringSync(), newer);
    await tester.pumpAndSettle();
    final original = FileSelectorPlatform.instance;
    addTearDown(() => FileSelectorPlatform.instance = original);
    for (final (id, custom) in const [
      ('grok', false),
      ('qwen', false),
      ('grok', true),
      ('qwen', true),
    ]) {
      final grok = id == 'grok';
      final extension = grok ? 'toml' : 'json';
      final file = File("${home.path}\\team's settings.$extension");
      if (custom) {
        file.writeAsStringSync(
          grok ? '# keep this setting\n' : '{"keep":true}',
        );
        addTearDown(file.delete);
        FileSelectorPlatform.instance = _ProfilePicker(file);
      }
      final configure = find.byKey(ValueKey('configure-$id'));
      await tester.ensureVisible(configure);
      await tester.pumpAndSettle();
      await tester.tap(configure.hitTestable());
      await tester.pumpAndSettle();
      final dialog = find.byType(AlertDialog).last;
      final strings = AppLocalizations.of(tester.element(dialog));
      if (grok) {
        final effort = find.byKey(const ValueKey('grok-effort'));
        await tester.ensureVisible(effort);
        await tester.pumpAndSettle();
        await tester.tap(effort.hitTestable());
        await tester.pumpAndSettle();
        await tester.tap(find.text(strings.thinkingHigh).last);
        await tester.pumpAndSettle();
      }
      final save = find.descendant(
        of: dialog,
        matching: custom
            ? find.widgetWithText(TextButton, strings.chooseClientConfig)
            : find.widgetWithText(FilledButton, strings.configureClient),
      );
      await tester.tap(save);
      await tester.pumpAndSettle();
      final copy = find.descendant(
        of: dialog,
        matching: find.widgetWithText(
          OutlinedButton,
          strings.copyLaunchCommand,
        ),
      );
      await tester.ensureVisible(copy);
      await tester.pumpAndSettle();
      copied = null;
      await tester.tap(copy.hitTestable());
      await tester.pumpAndSettle();
      final profile = custom
          ? " --profile '${file.path.replaceAll("'", "''")}'"
          : '';
      expect(copied, endsWith(' agent $id --saved$profile'));
      expect(copied, isNot(contains(r'$env:')));
      expect(copied, isNot(contains('sk-forge-')));
      if (custom) {
        final settings = file.readAsStringSync();
        expect(settings, contains('keep'));
        expect(settings, isNot(contains('sk-forge-')));
        if (grok) {
          expect(settings, contains('default_reasoning_effort = "high"'));
        }
      }
      await tester.tap(find.widgetWithText(TextButton, 'Close').last);
      await tester.pumpAndSettle();
      ScaffoldMessenger.of(tester.element(configure)).removeCurrentSnackBar();
    }
  });
}
