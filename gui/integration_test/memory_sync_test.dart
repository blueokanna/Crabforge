import 'dart:convert';
import 'dart:io';

import 'package:crabforge/l10n/app_localizations.dart';
import 'package:crabforge/main.dart';
import 'package:crabforge/src/rust/api.dart' as api;
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';

import 'desktop_widgets.dart';

void main() {
  final binding = IntegrationTestWidgetsFlutterBinding.ensureInitialized();
  testDesktopWidgets(
    'Encrypted sync across desktop layouts and user libraries',
    (tester) async {
      final home = Directory(Platform.environment['CRABFORGE_HOME'] ?? '');
      if (!home.uri.pathSegments.any(
        (s) => s.startsWith('crabforge-gui-test-'),
      )) {
        throw StateError('Use an isolated crabforge-gui-test-* data directory');
      }
      for (final (key, folder) in [
        ('CLAUDE_CONFIG_DIR', 'claude'),
        ('CODEX_HOME', 'codex'),
        ('PI_CODING_AGENT_DIR', 'pi'),
      ]) {
        if (Directory(Platform.environment[key] ?? '').uri !=
            Directory('${home.path}/$folder').uri) {
          throw StateError('Use an isolated $key');
        }
      }
      final note = File('${home.path}/memory/fixture.md');
      note.parent.createSync(recursive: true);
      const original = '# Fixture sync note\n';
      note.writeAsStringSync(original);
      final settings = File('${home.path}/settings.json');
      settings.writeAsStringSync(
        jsonEncode({
          'listen': '127.0.0.1:39841',
          'providers': [
            {
              'id': 'work',
              'models': ['fast'],
              'model_reasoning_levels': {
                'fast': ['low', 'high'],
              },
              'endpoints': {'gemini': 'http://127.0.0.1:1/v1beta'},
            },
          ],
        }),
      );
      final server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
      addTearDown(() => server.close(force: true));
      List<int>? encrypted;
      List<int>? object;
      List<int>? blob;
      var writes = 0;
      var throttleNextRead = false;
      server.listen((request) async {
        final s3 = request.uri.path.startsWith('/vault/');
        final azure = request.uri.path.startsWith('/fixturestore/');
        if (azure) {
          expectSync(
            request.uri.path,
            '/fixturestore/backup/crabforge.crabforge-backup',
          );
          expectSync(request.uri.queryParameters['sig'], 'fixture+sig=');
          expectSync(request.headers.value('authorization'), isNull);
          if (request.method == 'PUT') {
            expectSync(request.headers.value('x-ms-blob-type'), 'BlockBlob');
          }
        } else if (s3) {
          expectSync(
            request.uri.path,
            '/vault/memory/crabforge.crabforge-backup',
          );
          final auth = request.headers.value('authorization')!;
          expectSync(auth, startsWith('AWS4-HMAC-SHA256 Credential=client/'));
          expectSync(auth, contains('/auto/s3/aws4_request'));
          expectSync(auth, isNot(contains('s3-secret')));
        } else {
          expectSync(request.uri.path, '/dav/crabforge.crabforge-backup');
          expectSync(
            request.headers.value('authorization'),
            'Basic dXNlcjpwYXNz',
          );
        }
        if (throttleNextRead && request.method == 'GET') {
          throttleNextRead = false;
          request.response.statusCode = HttpStatus.tooManyRequests;
          request.response.headers.set('retry-after', '4');
        } else if (request.method == 'PUT') {
          writes++;
          if (!azure && !s3 && encrypted != null) {
            expectSync(request.headers.value('if-match'), '"fixture"');
          } else {
            expectSync(request.headers.value('if-none-match'), '*');
          }
          final content = await request.expand((chunk) => chunk).toList();
          if (azure) {
            blob = content;
          } else if (s3) {
            object = content;
          } else {
            encrypted = content;
          }
          request.response.statusCode = HttpStatus.created;
        } else if ((azure
                ? blob
                : s3
                ? object
                : encrypted)
            case final List<int> stored) {
          request.response.headers.set('etag', '"fixture"');
          request.response.contentLength = stored.length;
          request.response.add(stored);
        } else {
          request.response.statusCode = HttpStatus.notFound;
        }
        await request.response.close();
      });
      final dispatcher = tester.binding.platformDispatcher;
      // Native I/O and the loopback server complete between tester actions.
      // Let Flutter render those updates even while no pump is outstanding.
      final previousPolicy = binding.framePolicy;
      binding.framePolicy = LiveTestWidgetsFlutterBindingFramePolicy.fullyLive;
      addTearDown(() => binding.framePolicy = previousPolicy);
      addTearDown(dispatcher.clearLocalesTestValue);
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);
      const locale = Locale('en');
      dispatcher.localesTestValue = [locale];
      final strings = lookupAppLocalizations(locale);
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 800);
      await tester.pumpWidget(const CrabforgeApp());

      Future<void> waitFor(Finder finder, {bool startup = false}) async {
        final deadline = DateTime.now().add(
          Duration(seconds: startup ? 60 : 15),
        );
        final loadError = find.byType(SelectableText);
        while (finder.evaluate().isEmpty &&
            (!startup || loadError.evaluate().isEmpty) &&
            DateTime.now().isBefore(deadline)) {
          await Future<void>.delayed(const Duration(milliseconds: 50));
        }
        expect(
          finder,
          findsOneWidget,
          reason: [
            'Window state ${binding.lifecycleState}, writes $writes',
            ...tester.widgetList<SelectableText>(loadError).map((t) => t.data),
          ].join('\n'),
        );
        await tester.ensureVisible(finder);
        // A focused input or an active progress indicator can keep scheduling
        // frames. Only wait for the field and its route to become interactive.
        await tester.pump(const Duration(milliseconds: 350));
      }

      Future<void> tap(Finder finder) async {
        await waitFor(finder);
        await tester.tap(finder.hitTestable());
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 350));
      }

      Future<void> enter(String label, String value) async {
        final field = find.widgetWithText(TextField, label);
        await waitFor(field);
        await tester.enterText(field, value);
      }

      final gatewayMenu = find.byKey(const ValueKey('gateway-menu'));
      await waitFor(gatewayMenu, startup: true);
      await tester.tap(gatewayMenu.hitTestable());
      await tap(find.widgetWithText(MenuItemButton, strings.clients));
      final memory = find.widgetWithText(TextButton, strings.memoryLibrary);
      await tap(memory);
      await tap(find.widgetWithText(TextButton, strings.memorySync));
      await enter(
        strings.memorySyncUrl,
        'http://127.0.0.1:${server.port}/dav/',
      );
      await enter(strings.memorySyncUser, 'user');
      await enter(strings.memorySyncPassword, 'pass');
      await enter(strings.memorySyncPassphrase, 'fixture backup key');
      await tap(find.byKey(const ValueKey('sync-save')));
      await waitFor(find.byKey(const ValueKey('sync-interval-false-3')));
      await tap(find.widgetWithText(TextButton, strings.memorySyncPreview));
      await waitFor(find.text(strings.memorySyncChanges('0', '0', '0', '1')));
      expect(writes, 0);
      tester.view.physicalSize = const Size(560, 800);
      await tester.pump(const Duration(milliseconds: 350));
      await tap(find.widgetWithText(FilledButton, strings.memorySyncApply));
      await waitFor(find.text(strings.memorySyncComplete));
      expect(writes, 1);
      final saved = utf8.decode(encrypted!);
      expect(jsonDecode(saved)['format'], 'crabforge-backup');
      expect(saved, isNot(contains('Fixture sync note')));
      final plan = File('${home.path}/backup-sync-memory.bin');
      expect(plan.existsSync(), isTrue);
      expect(
        utf8.decode(plan.readAsBytesSync(), allowMalformed: true),
        isNot(contains('fixture backup key')),
      );
      await tap(find.byKey(const ValueKey('sync-interval-true-3')));
      await tap(find.text(strings.syncManual).last);
      await waitFor(find.byKey(const ValueKey('sync-interval-true-0')));
      final syncNow = find.byKey(const ValueKey('sync-now'));
      throttleNextRead = true;
      await tap(syncNow);
      await waitFor(find.textContaining(strings.syncRetryAfter));
      expect(tester.widget<FilledButton>(syncNow).onPressed, isNull);
      await waitFor(
        find.byWidgetPredicate(
          (widget) =>
              widget is FilledButton &&
              widget.key == const ValueKey('sync-now') &&
              widget.onPressed != null,
        ),
      );
      expect(find.textContaining(strings.syncRetryAfter), findsNothing);
      await tap(syncNow);
      await waitFor(find.text(strings.memorySyncChanges('0', '0', '0', '0')));
      expect(writes, 1);
      plan.writeAsStringSync('unreadable');
      await tap(find.byKey(const ValueKey('sync-refresh')));
      await waitFor(find.text(strings.syncUnavailable));
      expect(syncNow, findsNothing);
      expect(find.byKey(const ValueKey('sync-save')), findsNothing);
      await tap(find.byKey(const ValueKey('sync-off')));
      await waitFor(find.text(strings.syncSave));
      expect(plan.existsSync(), isFalse);
      final storage = find.byKey(const ValueKey('backup-storage'));
      await tap(storage);
      await tap(find.text('GitHub').last);
      await enter(strings.backupRepository, 'github://owner/repo');
      final token = find.widgetWithText(TextField, strings.backupToken);
      expect(tester.widget<TextField>(token).controller!.text, isEmpty);
      await enter(strings.backupToken, 'private-token');
      await tap(storage);
      await tap(find.text('S3').last);
      final secret = find.widgetWithText(TextField, strings.backupSecretKey);
      await waitFor(secret);
      expect(tester.widget<TextField>(secret).controller!.text, isEmpty);
      await enter(strings.backupBucket, 's3://vault/memory');
      await enter(strings.backupEndpoint, 'http://127.0.0.1:${server.port}');
      await enter(strings.backupRegion, 'auto');
      await enter(strings.backupAccessKey, 'client');
      await enter(strings.backupSecretKey, 's3-secret');
      await tap(find.widgetWithText(TextButton, strings.memorySyncPreview));
      await waitFor(find.text(strings.memorySyncChanges('0', '0', '0', '1')));
      expect(writes, 1);
      await enter(strings.backupRegion, 'us-east-1');
      await tester.pump();
      final apply = find.widgetWithText(FilledButton, strings.memorySyncApply);
      expect(tester.widget<FilledButton>(apply).onPressed, isNull);
      await enter(strings.backupRegion, 'auto');
      await tap(find.widgetWithText(TextButton, strings.memorySyncPreview));
      await waitFor(find.text(strings.memorySyncChanges('0', '0', '0', '1')));
      await tap(find.widgetWithText(FilledButton, strings.memorySyncApply));
      await waitFor(find.text(strings.memorySyncComplete));
      expect(writes, 2);
      final s3Backup = utf8.decode(object!);
      expect(jsonDecode(s3Backup)['format'], 'crabforge-backup');
      expect(s3Backup, isNot(contains('Fixture sync note')));
      expect(s3Backup, isNot(contains('s3-secret')));
      await tap(storage);
      await tap(find.text('Azure Blob').last);
      final credential = find.widgetWithText(
        TextField,
        strings.backupAzureCredential,
      );
      await waitFor(credential);
      expect(tester.widget<TextField>(credential).obscureText, isTrue);
      expect(tester.widget<TextField>(credential).controller!.text, isEmpty);
      final endpoint = 'http://127.0.0.1:${server.port}/fixturestore';
      const sas = 'sv=2023-11-03&sr=c&sp=rcw&sig=fixture%2Bsig%3D';
      await enter(strings.backupAzureCredential, '$endpoint/backup?$sas');
      await tester.pump();
      String value(String label) => tester
          .widget<TextField>(find.widgetWithText(TextField, label))
          .controller!
          .text;
      expect(
        value(strings.backupAzureContainer),
        'azure://fixturestore/backup',
      );
      expect(value(strings.backupAzureEndpoint), endpoint);
      await tap(find.widgetWithText(TextButton, strings.memorySyncPreview));
      await waitFor(find.text(strings.memorySyncChanges('0', '0', '0', '1')));
      expect(writes, 2);
      await tap(apply);
      await waitFor(find.text(strings.memorySyncComplete));
      expect(writes, 3);
      final azureBackup = utf8.decode(blob!);
      expect(jsonDecode(azureBackup)['format'], 'crabforge-backup');
      expect(azureBackup, isNot(contains('Fixture sync note')));
      expect(azureBackup, isNot(contains('fixture%2Bsig')));
      await enter(strings.backupAzureContainer, 'azure://different/backup');
      await tester.pump();
      expect(value(strings.backupAzureCredential), isEmpty);
      expect(tester.widget<FilledButton>(apply).onPressed, isNull);
      expect(note.readAsStringSync(), original);

      final close = find.widgetWithText(TextButton, 'Close').last;
      await tap(close);
      await tap(close);
      // The narrow layout places the first action group outside the viewport.
      final clients = Scrollable.of(tester.element(memory)).position;
      clients.jumpTo(clients.minScrollExtent);
      await tester.pump();
      final library = File('${home.path}/client-profiles.json');
      library.writeAsStringSync(
        jsonEncode({
          'Portable': {
            'codex': ['work/fast', 'group/review'],
          },
        }),
      );
      await tap(find.text(strings.quickClientSetup));
      await tap(find.text(strings.modelProfiles));
      await waitFor(find.byType(ChoiceChip).first);
      await tap(find.byKey(const ValueKey('profile-sync')));
      await enter(
        strings.memorySyncUrl,
        'http://127.0.0.1:${server.port}/dav/',
      );
      await enter(strings.memorySyncUser, 'user');
      await enter(strings.memorySyncPassword, 'pass');
      await enter(strings.memorySyncPassphrase, 'fixture backup key');
      await tap(find.byKey(const ValueKey('sync-save')));
      await tap(find.widgetWithText(TextButton, strings.memorySyncPreview));
      await waitFor(find.text(strings.keyGroupRemote));
      await waitFor(
        find.byWidgetPredicate(
          (w) =>
              w is SelectableText &&
              (w.data?.contains('codex · 1 · work/fast') ?? false),
        ),
      );
      expect(writes, 3);
      await tap(apply);
      await waitFor(find.text(strings.memorySyncComplete));
      expect(writes, 4);
      expect(utf8.decode(encrypted!), isNot(contains('Portable')));
      expect(
        File('${home.path}/backup-sync-profiles.bin').existsSync(),
        isTrue,
      );
      expect(plan.existsSync(), isFalse);
      await tap(find.byKey(const ValueKey('sync-off')));
      await waitFor(find.text(strings.syncSave));
      await tap(close);
      await waitFor(find.widgetWithText(InputChip, 'work/fast'));
      await tap(close);
      await tap(find.byKey(const ValueKey('configure-agy')));
      await waitFor(find.text(strings.agyGatewayHelp));
      expect(find.text(strings.chooseClientConfig), findsNothing);
      await tap(find.byKey(const ValueKey('agy-effort')));
      expect(find.text(strings.thinkingMedium), findsNothing);
      await tap(find.text(strings.thinkingHigh).last);
      await tap(find.widgetWithText(FilledButton, strings.save));
      await waitFor(
        find.byWidgetPredicate(
          (w) =>
              w is SelectableText &&
              (w.data?.endsWith(' agent agy --saved') ?? false),
        ),
      );
      final selection = File('${home.path}/agy-gateway.json');
      expect(jsonDecode(selection.readAsStringSync()), {
        'model': 'work/fast',
        'effort': 'high',
      });
      await tap(close);
      await tap(find.byKey(const ValueKey('configure-gemini')));
      await waitFor(find.text(strings.geminiGatewayHelp));
      expect(find.text(strings.chooseClientConfig), findsNothing);
      expect(find.byKey(const ValueKey('agy-effort')), findsNothing);
      await tap(find.widgetWithText(FilledButton, strings.save));
      await waitFor(
        find.byWidgetPredicate(
          (w) =>
              w is SelectableText &&
              (w.data?.endsWith(' agent gemini --saved') ?? false),
        ),
      );
      final gemini = File('${home.path}/gemini-gateway.json');
      expect(jsonDecode(gemini.readAsStringSync()), {
        'model': 'work/fast',
        'effort': '',
      });
      expect(File('${home.path}/.gemini/.env').existsSync(), isFalse);
      expect(jsonDecode(selection.readAsStringSync())['effort'], 'high');
      await tap(close);
      await tap(find.byKey(const ValueKey('agents-sync')));
      await waitFor(find.text(strings.syncAgentsHelp));
      await enter(
        strings.memorySyncUrl,
        'http://127.0.0.1:${server.port}/dav/',
      );
      await enter(strings.memorySyncUser, 'user');
      await enter(strings.memorySyncPassword, 'pass');
      await enter(strings.memorySyncPassphrase, 'fixture backup key');
      await tap(find.byKey(const ValueKey('sync-save')));
      await tap(find.widgetWithText(TextButton, strings.memorySyncPreview));
      await waitFor(
        find.byWidgetPredicate(
          (w) => w is SelectableText && w.data == '+ work/fast · high',
        ),
      );
      expect(writes, 4);
      await tap(apply);
      await waitFor(find.text(strings.memorySyncComplete));
      expect(writes, 5);
      expect(utf8.decode(encrypted!), isNot(contains('agy.model')));
      expect(utf8.decode(encrypted!), isNot(contains('gemini.model')));
      final agentsPlan = File('${home.path}/backup-sync-agents.bin');
      expect(agentsPlan.existsSync(), isTrue);
      selection.deleteSync();
      await tap(syncNow);
      await waitFor(find.text(strings.syncAgentsSkipped));
      expect(selection.existsSync(), isFalse);
      expect(writes, 5);
      await tap(find.byKey(const ValueKey('sync-off')));
      await waitFor(find.text(strings.syncSave));
      expect(agentsPlan.existsSync(), isFalse);
      await tap(close);
      final pi = File('${home.path}/pi/settings.json');
      pi.parent.createSync(recursive: true);
      const local = '{"theme":"dark","defaultModel":"private-fixture"}';
      pi.writeAsStringSync(local);
      await tap(find.byKey(const ValueKey('agent-files-sync')));
      await waitFor(find.text(strings.syncAgentFilesHelp));
      await enter(
        strings.memorySyncUrl,
        'http://127.0.0.1:${server.port}/dav/',
      );
      await enter(strings.memorySyncUser, 'user');
      await enter(strings.memorySyncPassword, 'pass');
      await enter(strings.memorySyncPassphrase, 'fixture backup key');
      await tap(find.byKey(const ValueKey('sync-save')));
      await tap(find.widgetWithText(TextButton, strings.memorySyncPreview));
      await waitFor(find.text('Pi · theme'));
      expect(find.textContaining('private-fixture'), findsNothing);
      expect(writes, 5);
      await tap(apply);
      await waitFor(find.text(strings.memorySyncComplete));
      expect(writes, 6);
      expect(pi.readAsStringSync(), local);
      expect(utf8.decode(encrypted!), isNot(contains('agentFiles')));
      final filesPlan = File('${home.path}/backup-sync-agent-files.bin');
      expect(filesPlan.existsSync(), isTrue);
      await tap(find.byKey(const ValueKey('sync-off')));
      await waitFor(find.text(strings.syncSave));
      expect(filesPlan.existsSync(), isFalse);
      await tap(close);
      await tap(close);
      final cfg = settings.existsSync()
          ? jsonDecode(settings.readAsStringSync()) as Map<String, dynamic>
          : <String, dynamic>{};
      cfg['classify_timeout'] = 19;
      cfg['redact_requests'] = true;
      settings.writeAsStringSync(jsonEncode(cfg));
      await tap(
        find
            .descendant(
              of: find.byType(NavigationBar),
              matching: find.text(strings.gateway),
            )
            .first,
      );
      await tap(find.byKey(const ValueKey('settings-sync')));
      await waitFor(find.text(strings.syncSettingsHelp));
      await enter(
        strings.memorySyncUrl,
        'http://127.0.0.1:${server.port}/dav/',
      );
      await enter(strings.memorySyncUser, 'user');
      await enter(strings.memorySyncPassword, 'pass');
      await enter(strings.memorySyncPassphrase, 'fixture backup key');
      await tap(find.byKey(const ValueKey('sync-save')));
      await tap(find.widgetWithText(TextButton, strings.memorySyncPreview));
      await waitFor(find.text(strings.classifyTimeoutSeconds));
      expect(writes, 6);
      await tap(apply);
      await waitFor(find.text(strings.memorySyncComplete));
      expect(writes, 7);
      expect(utf8.decode(encrypted!), isNot(contains('classifyTimeout')));
      expect(
        File('${home.path}/backup-sync-settings.bin').existsSync(),
        isTrue,
      );
      cfg.remove('classify_timeout');
      settings.writeAsStringSync(jsonEncode(cfg));
      await tap(syncNow);
      await waitFor(find.text(strings.memorySyncComplete));
      expect(writes, 8);
      expect(
        jsonDecode(settings.readAsStringSync())['redact_requests'],
        isTrue,
      );
      await tap(find.byKey(const ValueKey('sync-off')));
      await waitFor(find.text(strings.syncSave));
      await tap(close);
      (cfg['providers'] as List).add({
        'id': 'relay',
        'key_env': 'LOCAL_RELAY_FIXTURE',
        'models': ['fast'],
        'endpoints': {'responses': 'https://api.example.org/v1'},
      });
      settings.writeAsStringSync(jsonEncode(cfg));
      await tap(
        find
            .descendant(
              of: find.byType(NavigationBar),
              matching: find.text(strings.providers),
            )
            .first,
      );
      await tap(find.byKey(const ValueKey('providers-sync')));
      await waitFor(find.text(strings.syncProvidersHelp));
      await enter(
        strings.memorySyncUrl,
        'http://127.0.0.1:${server.port}/dav/',
      );
      await enter(strings.memorySyncUser, 'user');
      await enter(strings.memorySyncPassword, 'pass');
      await enter(strings.memorySyncPassphrase, 'fixture backup key');
      await tap(find.widgetWithText(TextButton, strings.memorySyncPreview));
      await waitFor(find.text(strings.syncProvidersSkipped));
      await waitFor(
        find.byWidgetPredicate(
          (w) =>
              w is SelectableText &&
              (w.data?.contains('https://api.example.org') ?? false),
        ),
      );
      expect(writes, 8);
      await tap(apply);
      await waitFor(find.text(strings.memorySyncComplete));
      expect(writes, 9);
      expect(utf8.decode(encrypted!), isNot(contains('api.example.org')));
      expect(
        File('${home.path}/backup-sync-providers.bin').existsSync(),
        isFalse,
      );
      await tap(close);
      await tap(gatewayMenu);
      await tap(find.widgetWithText(MenuItemButton, strings.clients));
      for (final (section, title, width) in [
        ('commands', strings.agentCommands, 560.0),
        ('subagents', strings.agentSubagents, 1200.0),
        ('rules', strings.agentRules, 560.0),
        ('skills', strings.agentSkills, 560.0),
        ('plugins', strings.pluginBundles, 560.0),
        ('hooks', strings.agentHooks, 560.0),
        ('environment', strings.agentEnvironment, 560.0),
        ('instructions', strings.agentInstructions, 1200.0),
      ]) {
        tester.view.physicalSize = Size(width, 800);
        await tester.pumpAndSettle();
        final instructions = section == 'instructions';
        final plugins = section == 'plugins';
        final path = File(
          instructions
              ? '${home.path}/project-instructions/sets.json'
              : plugins
              ? '${home.path}/plugin-bundles/index.json'
              : '${home.path}/$section/library.json',
        );
        path.parent.createSync(recursive: true);
        final environment = section == 'environment';
        final name = environment ? 'FIXTURE_MODE' : 'review-$section';
        final rules = section == 'rules';
        final skills = section == 'skills';
        final hooks = section == 'hooks';
        final collection = environment
            ? 'variables'
            : rules || skills || hooks
            ? section
            : 'entries';
        if (instructions) {
          final initial = jsonDecode(await api.instructionSets());
          await api.saveInstructionSet(
            id: name,
            name: 'Review instructions',
            text: 'Read the fixture.',
            enabled: true,
            agents: ['claude'],
            revision: initial['revision'],
          );
        } else if (plugins) {
          final source = Directory('${home.path}/plugin-source');
          final manifest = File('${source.path}/.claude-plugin/plugin.json');
          manifest.parent.createSync(recursive: true);
          manifest.writeAsStringSync(
            jsonEncode({'name': name, 'description': 'Read the fixture.'}),
          );
          final preview = jsonDecode(
            await api.previewPluginBundle(source: source.path),
          );
          await api.savePluginBundle(
            source: source.path,
            content: preview['content'],
          );
        } else if (skills) {
          final source = Directory('${home.path}/skill-source')..createSync();
          File('${source.path}/SKILL.md').writeAsStringSync(
            '---\nname: $name\ndescription: Review\n---\nRead the fixture.\n',
          );
          File('${source.path}/data.bin').writeAsBytesSync([0, 255, 128]);
          final library = jsonDecode(
            await api.importAgentSkill(source: source.path, agents: []),
          );
          await api.saveSkillGroup(
            name: 'Quality checks',
            skills: [name],
            revision: library['group_revision'],
          );
        } else if (environment) {
          await api.saveAgentVariable(
            name: name,
            value: 'Read the fixture.',
            agents: [],
          );
        } else if (hooks) {
          await api.saveAgentHook(
            source: jsonEncode({
              'name': name,
              'event': 'after-tool',
              'matcher': 'edit',
              'command': 'echo Read the fixture.',
              'timeout': 10,
              'agents': [],
            }),
          );
        } else {
          path.writeAsStringSync(
            jsonEncode({
              collection: {
                name: {
                  'name': name,
                  if (rules) ...{
                    'paths': ['src/**'],
                    'body': 'Read the fixture.',
                  } else ...{
                    'description': 'Review',
                    'prompt': 'Read the fixture.',
                  },
                  'agents': [],
                },
              },
              'applied': rules ? [] : {},
              'pending': null,
            }),
          );
        }
        // A narrow layout can restore the scroll position below the whole
        // resources panel when the window expands. Reveal it before tapping.
        await tester.ensureVisible(find.text(title, skipOffstage: false));
        await tester.pumpAndSettle();
        await tap(find.text(title));
        if (instructions) await tap(find.text(strings.instructionSets));
        await tap(find.byKey(const ValueKey('resource-sync-definitions')));
        await waitFor(
          find.text(switch (section) {
            'skills' => strings.syncSkillsHelp,
            'plugins' => strings.syncPluginsHelp,
            'rules' => strings.syncRuleDefinitionsHelp,
            'hooks' => strings.syncHooksHelp,
            'environment' => strings.syncEnvironmentHelp,
            'instructions' => strings.syncInstructionsHelp,
            _ => strings.syncResourcesHelp,
          }),
        );
        await enter(
          strings.memorySyncUrl,
          'http://127.0.0.1:${server.port}/dav/',
        );
        await enter(strings.memorySyncUser, 'user');
        await enter(strings.memorySyncPassword, 'pass');
        await enter(strings.memorySyncPassphrase, 'fixture backup key');
        await tap(find.widgetWithText(TextButton, strings.memorySyncPreview));
        await waitFor(
          find.descendant(
            of: find.byType(AlertDialog),
            matching: find.text(name),
          ),
        );
        expect(
          find.descendant(
            of: find.byType(AlertDialog),
            matching: find.textContaining('Read the fixture.'),
          ),
          findsNothing,
        );
        if (rules) {
          expect(
            find.byWidgetPredicate(
              (w) =>
                  w is SelectableText && (w.data?.contains('src/**') ?? false),
            ),
            findsOneWidget,
          );
        }
        if (skills) {
          expect(
            find.descendant(
              of: find.byType(AlertDialog),
              matching: find.text('Quality checks'),
            ),
            findsOneWidget,
          );
        }
        await tap(apply);
        await waitFor(find.text(strings.memorySyncComplete));
        expect(utf8.decode(encrypted!), isNot(contains(name)));
        final saved = jsonDecode(path.readAsStringSync());
        if (plugins) {
          expect(saved[r'$bundles'][name]['source'], endsWith('plugin-source'));
          expect(saved['sync_baselines'], isNotEmpty);
          expect(
            Directory('${path.parent.path}/claude-projects').existsSync(),
            isFalse,
          );
          await tap(close);
          await tap(close);
          continue;
        }
        if (instructions) {
          expect(saved['sets'].single['agents'], ['claude']);
          expect(saved['baselines'], isNotEmpty);
          expect(
            jsonDecode(await api.agentInstructions(agent: 'claude'))['text'],
            isEmpty,
          );
          await tap(close);
          await tap(close);
          await tap(close);
          continue;
        }
        if (skills) {
          expect(saved['groups'].single['skills'], [name]);
          expect(saved['group_baselines'], isNotEmpty);
          expect(utf8.decode(encrypted!), isNot(contains('Quality checks')));
        }
        expect(saved[collection][name]['agents'], isEmpty);
        if (environment) {
          expect(saved[collection][name]['value'], 'Read the fixture.');
        }
        expect(saved[hooks ? 'publications' : 'applied'], isEmpty);
        expect(saved['sync_baselines'], isNotEmpty);
        await tap(close);
        await tap(close);
      }
      expect(writes, 17);
      expect(tester.takeException(), isNull);
    },
  );
}
