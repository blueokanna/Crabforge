import 'dart:convert';
import 'dart:io';

import 'package:crabforge/collection_view.dart';
import 'package:crabforge/main.dart';
import 'package:crabforge/project_mcp.dart';
import 'package:crabforge/src/rust/api.dart' as native;
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';

import 'desktop_widgets.dart';

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();

  testDesktopWidgets('Manage native project MCP entries in both layouts', (
    tester,
  ) async {
    final home = Directory(Platform.environment['CRABFORGE_HOME'] ?? '');
    if (!home.uri.pathSegments.any(
      (s) => s.startsWith('crabforge-gui-test-'),
    )) {
      throw StateError('Use an isolated Crabforge test home');
    }
    final project = Directory('${home.path}/project')
      ..createSync(recursive: true);
    final config = File('${project.path}/.mcp.json');
    config.writeAsStringSync('{"mcpServers":{"existing":{"command":"other"}}}');

    addTearDown(tester.binding.platformDispatcher.clearLocalesTestValue);
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    tester.binding.platformDispatcher.localesTestValue = [const Locale('en')];
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(560, 800);
    await tester.pumpWidget(const CrabforgeApp());

    Future<void> waitFor(Finder target) async {
      final deadline = DateTime.now().add(const Duration(seconds: 10));
      while (target.evaluate().isEmpty && DateTime.now().isBefore(deadline)) {
        await tester.pump(const Duration(milliseconds: 50));
      }
      expect(target, findsOneWidget);
      await tester.pumpAndSettle();
    }

    Future<void> tap(Finder target) async {
      await waitFor(target);
      await tester.ensureVisible(target);
      await tester.pumpAndSettle();
      await tester.tap(target);
      await tester.pumpAndSettle();
    }

    Future<void> saveEditor() async {
      await tap(find.widgetWithText(FilledButton, 'Save'));
      final error = find.descendant(
        of: find.byType(AlertDialog),
        matching: find.byType(SelectableText),
      );
      final deadline = DateTime.now().add(const Duration(seconds: 10));
      while (find.byType(AlertDialog).evaluate().isNotEmpty &&
          error.evaluate().isEmpty &&
          DateTime.now().isBefore(deadline)) {
        await tester.pump(const Duration(milliseconds: 50));
      }
      if (error.evaluate().isNotEmpty) {
        fail(
          'MCP editor rejected the update. ${tester.widget<SelectableText>(error).data}',
        );
      }
      expect(find.byType(AlertDialog), findsNothing);
    }

    await tap(find.byKey(const ValueKey('gateway-menu')));
    await tap(find.widgetWithText(MenuItemButton, 'Client connections'));
    await tap(find.text('Project MCP'));
    final page = find.byType(ProjectMcp);
    await waitFor(page);
    await tester.enterText(
      find.widgetWithText(TextField, 'Project folder'),
      project.path,
    );
    await tap(find.text('Open project'));
    await tap(find.text('Add MCP server'));
    await tester.enterText(
      find.widgetWithText(TextField, 'Server name'),
      'diagnostics',
    );
    await tester.enterText(
      find.widgetWithText(TextField, 'JSON'),
      '{"type":"stdio","command":"fixture"}',
    );
    await tap(find.widgetWithText(FilledButton, 'Save'));
    await waitFor(find.text('diagnostics'));
    Map<String, dynamic> servers() =>
        jsonDecode(config.readAsStringSync())['mcpServers']
            as Map<String, dynamic>;
    expect(servers()['diagnostics']['command'], 'fixture');
    expect(servers()['existing']['command'], 'other');

    Finder action(String label, {Finder? inTile}) =>
        find.descendant(of: inTile ?? page, matching: find.byTooltip(label));
    final tile = find.byKey(const ValueKey('diagnostics'));
    await tap(action('Grid view'));
    expect(
      find.descendant(of: page, matching: find.byType(SliverGrid)),
      findsOneWidget,
    );
    tester.view.physicalSize = const Size(1280, 900);
    await tester.pumpAndSettle();
    await tap(action('Edit MCP server', inTile: tile));
    final external = config.readAsStringSync().replaceFirst(
      '"other"',
      '"external"',
    );
    config.writeAsStringSync(external);
    await tap(find.widgetWithText(FilledButton, 'Save'));
    await waitFor(find.textContaining('project MCP settings changed'));
    expect(config.readAsStringSync(), external);
    await tap(find.widgetWithText(TextButton, 'Cancel'));
    await tap(find.text('Reload'));
    await tap(action('List view'));
    await tap(action('Remove', inTile: tile));
    await tap(find.widgetWithText(TextButton, 'Remove'));
    expect(servers().keys, ['existing']);
    expect(servers()['existing']['command'], 'external');

    await tap(find.text('MCP library'));
    final library = find.byKey(const ValueKey('project-mcp-library'));
    Finder inLibrary(Finder target) =>
        find.descendant(of: library, matching: target);
    await tap(inLibrary(find.text('Add MCP server')));
    await tester.enterText(
      find.widgetWithText(TextField, 'Server name'),
      'shared-diagnostics',
    );
    await tester.enterText(
      find.widgetWithText(TextField, 'JSON'),
      r'{"transport":"stdio","command":"shared-fixture","args":["--format","json"],"env":{"TOKEN":"${DIAGNOSTICS_TOKEN}"}}',
    );
    final idle = find.byKey(const ValueKey('mcp-idle'));
    await tester.ensureVisible(idle);
    await tester.enterText(idle, '75');
    await tap(find.widgetWithText(FilledButton, 'Save'));
    await tap(find.byTooltip('Assign to this project'));
    await waitFor(find.byTooltip('Unassign from this project'));
    expect(servers()['shared-diagnostics']['command'], 'shared-fixture');
    expect(
      servers()['shared-diagnostics']['env']['TOKEN'],
      r'${DIAGNOSTICS_TOKEN}',
    );
    Future<Map> policy() async =>
        jsonDecode(
              await native.projectMcpLibrary(),
            )['servers'].single['server']['config']
            as Map;
    expect((await policy())['idle_timeout'], 75);
    final dav = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
    addTearDown(() => dav.close(force: true));
    List<int>? encrypted;
    final conditions = <String?>[];
    dav.listen((request) async {
      if (request.method == 'PUT') {
        conditions.add(request.headers.value(HttpHeaders.ifNoneMatchHeader));
        encrypted = await request.fold<List<int>>(
          [],
          (all, data) => all..addAll(data),
        );
        request.response.statusCode = HttpStatus.created;
      } else if (encrypted case final data?) {
        request.response.headers.set(HttpHeaders.etagHeader, '"fixture"');
        request.response.add(data);
      } else {
        request.response.statusCode = HttpStatus.notFound;
      }
      await request.response.close();
    });
    final beforeSync = config.readAsStringSync();
    await tap(inLibrary(find.byKey(const ValueKey('mcp-sync-definitions'))));
    await tester.enterText(
      find.widgetWithText(TextField, 'WebDAV collection or backup URL'),
      'http://127.0.0.1:${dav.port}/dav/',
    );
    await tester.enterText(
      find.widgetWithText(TextField, 'Backup passphrase'),
      'project mcp sync fixture',
    );
    await tap(find.widgetWithText(TextButton, 'Preview'));
    await waitFor(
      find.byWidgetPredicate(
        (w) =>
            w is SelectableText &&
            (w.data?.contains('stdio · shared-fixture') ?? false),
      ),
    );
    expect(encrypted, isNull);
    await tap(find.widgetWithText(FilledButton, 'Apply sync'));
    await waitFor(find.text('Sync complete'));
    expect(conditions, ['*']);
    expect(utf8.decode(encrypted!), isNot(contains('DIAGNOSTICS_TOKEN')));
    await tap(find.widgetWithText(TextButton, 'Close').last);
    await waitFor(find.byTooltip('Unassign from this project'));
    expect(config.readAsStringSync(), beforeSync);
    expect(
      servers()['shared-diagnostics'].containsKey('idle_timeout'),
      isFalse,
    );
    tester.view.physicalSize = const Size(560, 800);
    await tester.pumpAndSettle();
    await tap(inLibrary(find.byTooltip('Edit MCP server')));
    await tap(find.text('Keep the server running when idle'));
    expect(idle, findsNothing);
    await tap(find.text('Enabled'));
    final disabled = find.byKey(const ValueKey('mcp-disabled-tools'));
    await tester.ensureVisible(disabled);
    await tester.enterText(disabled, 'invalid/tool');
    await tap(find.widgetWithText(FilledButton, 'Save'));
    await waitFor(find.textContaining('invalid disabled MCP tool name'));
    expect(find.textContaining('Stack backtrace'), findsNothing);
    expect((await policy())['idle_timeout'], 75);
    const tools = 'write_file, delete_file，write_file';
    // Saving temporarily disables the input. Tap to reopen the native text
    // connection even when the test binding remembers the same field.
    await tap(disabled);
    await tester.enterText(disabled, tools);
    expect(tester.state<FormFieldState<String>>(disabled).value, tools);
    await saveEditor();
    await waitFor(inLibrary(find.text('Disabled')));
    expect(servers().keys, ['existing']);
    final saved = await policy();
    expect(saved['hidden'], isTrue);
    expect(saved['keep_alive'], isTrue);
    expect(saved['disabled_tools'], ['delete_file', 'write_file']);
    expect(saved.containsKey('idle_timeout'), isFalse);
    await tap(inLibrary(find.byTooltip('Edit MCP server')));
    await tap(find.text('Enabled'));
    await tap(find.text('Use the MCP router when enabled'));
    await tap(find.widgetWithText(FilledButton, 'Save'));
    await waitFor(find.textContaining('requires the MCP router'));
    expect(servers().keys, ['existing']);
    await tap(disabled);
    await tester.enterText(disabled, '');
    expect(tester.state<FormFieldState<String>>(disabled).value, isEmpty);
    await saveEditor();
    await waitFor(inLibrary(find.byTooltip('Unassign from this project')));
    expect((await policy())['hub'], 'direct');
    expect(servers()['shared-diagnostics']['command'], 'shared-fixture');
    expect(servers()['shared-diagnostics']['args'], ['--format', 'json']);
    expect(
      servers()['shared-diagnostics']['env']['TOKEN'],
      r'${DIAGNOSTICS_TOKEN}',
    );
    await tap(inLibrary(find.byTooltip('Grid view')));
    expect(inLibrary(find.byType(SliverGrid)), findsOneWidget);
    tester.view.physicalSize = const Size(560, 800);
    await tester.pumpAndSettle();
    await tap(find.byTooltip('Unassign from this project'));
    await waitFor(find.byTooltip('Assign to this project'));
    expect(servers().keys, ['existing']);
    expect(servers()['existing']['command'], 'external');

    await tap(inLibrary(find.byTooltip('Assign to this project')));
    await waitFor(inLibrary(find.byTooltip('Unassign from this project')));
    final edited = config.readAsStringSync().replaceFirst(
      'shared-fixture',
      'manual-mcp-command',
    );
    config.writeAsStringSync(edited);
    await tap(inLibrary(find.byTooltip('Remove')));
    await tap(find.widgetWithText(TextButton, 'Remove'));
    final retained = find.ancestor(
      of: inLibrary(find.text('Existing file kept')),
      matching: find.byType(CollectionTile),
    );
    await waitFor(retained);
    expect(tester.widget<CollectionTile>(retained).grid, isTrue);
    await tap(inLibrary(find.byTooltip('List view')));
    expect(tester.widget<CollectionTile>(retained).grid, isFalse);
    expect(config.readAsStringSync(), edited);
    await tap(inLibrary(find.text('Add MCP server')));
    await tester.enterText(
      find.widgetWithText(TextField, 'Server name'),
      'remote',
    );
    await tester.enterText(
      find.widgetWithText(TextField, 'JSON'),
      r'{"transport":"http","url":"https://example.org/mcp"}',
    );
    await saveEditor();
    final login = find.byKey(const ValueKey('mcp-oauth-remote'));
    await waitFor(login);
    await tap(login);
    expect(find.text('https://example.org'), findsOneWidget);
    expect(
      find.widgetWithText(TextField, 'Public OAuth client ID (optional)'),
      findsOneWidget,
    );
    await tap(find.widgetWithText(TextButton, 'Cancel'));
    expect(config.readAsStringSync(), edited);

    // Simulate account references restored on a device without their local
    // credential files. Switching and removal must still work offline.
    await tap(inLibrary(find.widgetWithText(TextButton, 'Close')));
    final file = File('${home.path}/project-mcp/library.json');
    final store = jsonDecode(file.readAsStringSync()) as Map;
    final ids = ['a' * 43, 'b' * 43];
    store['servers']['remote']['oauth'] = {
      'active': ids.first,
      'epoch': 'e' * 43,
      'entries': [
        {'id': ids.first, 'label': 'Work', 'at': 12345},
        {'id': ids.last, 'label': 'Home', 'at': 23456},
      ],
    };
    file.writeAsStringSync(jsonEncode(store));
    await tap(find.text('MCP library'));
    await tap(login);
    await waitFor(find.text('Home'));
    expect(find.text('Account status unavailable'), findsNWidgets(2));
    await tap(find.text('Home'));
    await waitFor(inLibrary(find.byTooltip('Switch account')));
    await tap(login);
    final active = find.byKey(ValueKey('mcp-account-${ids.last}'));
    await waitFor(active);
    expect(tester.widget<ListTile>(active).selected, isTrue);
    await tap(find.text('Add account'));
    await tap(find.widgetWithText(FilledButton, 'Web sign-in'));
    await waitFor(find.text('This field is required.'));
    await tap(find.widgetWithText(TextButton, 'Cancel'));
    await tap(login);
    await tap(
      find.descendant(of: active, matching: find.byTooltip('Sign out')),
    );
    await waitFor(inLibrary(find.byTooltip('Switch account')));
    await tap(login);
    await waitFor(find.text('Work'));
    expect(find.text('Home'), findsNothing);
    await tap(find.byTooltip('Sign out'));
    await waitFor(inLibrary(find.byTooltip('Web sign-in')));
    expect(config.readAsStringSync(), edited);
  });
}
