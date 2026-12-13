import 'dart:convert';
import 'dart:io';

import 'package:crabforge/main.dart';
import 'package:crabforge/project_instructions.dart';
import 'package:crabforge/src/rust/api.dart' as native;
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';

import 'desktop_widgets.dart';

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();
  testDesktopWidgets(
    'Antigravity shares one instruction file and publication schedule',
    (tester) async {
      final root = Directory(Platform.environment['CRABFORGE_HOME'] ?? '');
      final profile = Platform.isWindows ? 'USERPROFILE' : 'HOME';
      if (!root.uri.pathSegments.any(
            (s) => s.startsWith('crabforge-gui-test-'),
          ) ||
          Directory(Platform.environment[profile] ?? '').uri != root.uri) {
        throw StateError('Use an isolated Antigravity home');
      }
      final file = File('${root.path}/.gemini/config/GEMINI.md');
      final original = utf8.encode('\ufeff# Native Markdown\r\n');
      file.parent.createSync(recursive: true);
      file.writeAsBytesSync(original);
      addTearDown(tester.binding.platformDispatcher.clearLocalesTestValue);
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);
      tester.binding.platformDispatcher.localesTestValue = [const Locale('en')];
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 800);
      await tester.pumpWidget(const CrabforgeApp());
      await openClientConnections(tester);
      final editor = find.byType(ProjectInstructionsEditor);
      final field = find.descendant(
        of: editor,
        matching: find.byType(TextField),
      );
      Future<int> settle() => tester.pumpAndSettle(
        const Duration(milliseconds: 50),
        EnginePhase.sendSemanticsUpdate,
        const Duration(seconds: 15),
      );
      Future<void> tap(Finder finder) async {
        final end = DateTime.now().add(const Duration(seconds: 15));
        while (finder.evaluate().isEmpty && DateTime.now().isBefore(end)) {
          await tester.pump(const Duration(milliseconds: 50));
        }
        expect(finder, findsOneWidget);
        await tester.ensureVisible(finder);
        await settle();
        await tester.tap(finder.hitTestable());
        await settle();
      }

      Future<void> open(String agent) async {
        tester
            .widget<DropdownMenu<String>>(find.byType(DropdownMenu<String>))
            .onSelected!(agent);
        await tester.pumpAndSettle();
        await tap(find.widgetWithText(OutlinedButton, 'User instructions'));
        await tap(field);
        expect(
          find.textContaining('Antigravity and agy share this file'),
          findsOneWidget,
        );
      }

      await open('agy');
      await tester.enterText(field, 'One shared instruction.');
      await tester.pumpAndSettle();
      await tap(find.widgetWithText(FilledButton, 'Save'));
      final toggle = find.descendant(
        of: editor,
        matching: find.byType(SwitchListTile),
      );
      await tap(toggle);
      await tap(find.widgetWithText(TextButton, 'Close'));
      expect(file.readAsStringSync(), contains('One shared instruction.\r\n'));
      expect(
        jsonDecode(
          await native.agentInstructions(agent: 'antigravity'),
        )['auto_publish'],
        true,
      );
      tester.view.physicalSize = const Size(520, 760);
      await tester.pumpAndSettle();
      await open('antigravity');
      expect(
        tester.widget<TextField>(field).controller!.text,
        'One shared instruction.',
      );
      expect(tester.widget<SwitchListTile>(toggle).value, isTrue);
      await tap(toggle);
      expect(
        jsonDecode(
          await native.agentInstructions(agent: 'agy'),
        )['auto_publish'],
        isNot(true),
      );
      await tap(find.widgetWithText(TextButton, 'Restore previous version'));
      await tap(find.widgetWithText(FilledButton, 'Restore previous version'));
      expect(file.readAsBytesSync(), original);
      await tap(find.text('Instruction sets'));
      final setText = find.byKey(const ValueKey('instruction-set-text'));
      for (final name in ['Review', 'Tests']) {
        await tap(find.text('New instruction set'));
        await tester.enterText(
          find.byKey(const ValueKey('instruction-set-name')),
          name,
        );
        await tester.enterText(
          find.byKey(const ValueKey('instruction-set-id')),
          name.toLowerCase(),
        );
        final recipient = find.byKey(const ValueKey('instruction-client-agy'));
        expect(tester.widget<FilterChip>(recipient).selected, isTrue);
        if (name == 'Tests') {
          await tap(find.byKey(const ValueKey('instruction-client-codex')));
          await tap(find.byKey(const ValueKey('instruction-client-pi')));
        }
        await tester.enterText(setText, 'Run $name.');
        await tester.pumpAndSettle();
        await tap(find.widgetWithText(FilledButton, 'Save').last);
      }
      await tap(
        find.descendant(
          of: find.byKey(const ValueKey('instruction-tests')),
          matching: find.byTooltip('Move up'),
        ),
      );
      await tap(find.text('Client additions'));
      await tester.enterText(setText, 'Only for Antigravity.');
      await tap(find.widgetWithText(FilledButton, 'Save').last);
      expect(file.readAsBytesSync(), original);
      expect(
        jsonDecode(await native.composeInstructions(agent: 'codex'))['text'],
        'Run Tests.',
      );
      await tap(find.widgetWithText(FilledButton, 'Preview'));
      const preview = 'Run Tests.\n\nRun Review.\n\nOnly for Antigravity.';
      expect(
        find.byWidgetPredicate((w) => w is SelectableText && w.data == preview),
        findsOneWidget,
      );
      await tap(find.widgetWithText(FilledButton, 'Publish instructions'));
      expect(tester.widget<TextField>(field).controller!.text, preview);
      expect(
        file.readAsStringSync(),
        contains(preview.replaceAll('\n', '\r\n')),
      );
      await tap(find.widgetWithText(TextButton, 'Restore previous version'));
      await tap(find.widgetWithText(FilledButton, 'Restore previous version'));
      final source = File('${root.path}/review.md')
        ..writeAsStringSync('Check the first version.');
      await tap(find.text('Instruction sets'));
      await tap(
        find.descendant(
          of: find.byKey(const ValueKey('instruction-review')),
          matching: find.byTooltip('Edit instruction set'),
        ),
      );
      await tap(find.byKey(const ValueKey('instruction-link')));
      await tester.enterText(
        find.byKey(const ValueKey('instruction-source')),
        source.path,
      );
      await settle();
      await tap(find.widgetWithText(FilledButton, 'Save').last);
      await tap(find.widgetWithText(FilledButton, 'Preview'));
      final follow = find.byKey(const ValueKey('instruction-follow'));
      expect(tester.widget<SwitchListTile>(follow).value, isFalse);
      source.writeAsStringSync('Review current changes.');
      await tap(find.widgetWithText(FilledButton, 'Publish instructions'));
      expect(file.readAsBytesSync(), original);
      expect(find.textContaining('preview again'), findsOneWidget);
      await tap(find.widgetWithText(FilledButton, 'Preview'));
      await tap(follow);
      await tap(find.widgetWithText(FilledButton, 'Publish instructions'));
      expect(
        tester.widget<TextField>(field).controller!.text,
        preview.replaceFirst('Run Review.', 'Review current changes.'),
      );
      expect(jsonDecode(await native.instructionSets())['following'], ['agy']);
      await tap(find.text('Instruction sets'));
      await tap(find.byKey(const ValueKey('instruction-stop-following')));
      expect(jsonDecode(await native.instructionSets())['following'], isEmpty);
      await tap(find.widgetWithText(TextButton, 'Close').last);
      await tap(find.widgetWithText(TextButton, 'Restore previous version'));
      await tap(find.widgetWithText(FilledButton, 'Restore previous version'));
      expect(source.readAsStringSync(), 'Review current changes.');
      await tap(find.widgetWithText(TextButton, 'Close'));
      expect(file.readAsBytesSync(), original);

      final pi = Directory(Platform.environment['PI_CODING_AGENT_DIR']!);
      expect(pi.uri, root.uri.resolve('pi/'));
      final override = File('${pi.path}/AGENTS.override.md');
      override.parent.createSync(recursive: true);
      override.writeAsBytesSync(original);
      tester
          .widget<DropdownMenu<String>>(find.byType(DropdownMenu<String>))
          .onSelected!('pi');
      await settle();
      await tap(find.widgetWithText(OutlinedButton, 'User instructions'));
      await tap(find.text('Instruction sets'));
      await tap(find.widgetWithText(FilledButton, 'Preview'));
      expect(find.byKey(const ValueKey('instruction-follow')), findsNothing);
      await tap(find.widgetWithText(FilledButton, 'Publish instructions'));
      expect(tester.widget<TextField>(field).controller!.text, 'Run Tests.');
      expect(override.readAsStringSync(), contains('Run Tests.\r\n'));
      expect(File('${pi.path}/AGENTS.md').existsSync(), isFalse);
      expect(file.readAsBytesSync(), original);
      await tap(find.widgetWithText(TextButton, 'Close'));
    },
  );
}
