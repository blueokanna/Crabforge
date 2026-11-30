import 'dart:convert';
import 'dart:io';

import 'package:crabforge/main.dart' as app;
import 'package:crabforge/l10n/app_localizations.dart';
import 'package:crabforge/src/rust/api.dart' as native;
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();

  testWidgets(
    'the installed runner loads Rust and serves an authenticated catalog',
    (tester) async {
      if (!Platform.isAndroid &&
          Platform.environment['CRABFORGE_HOME'] == null) {
        throw StateError('Set CRABFORGE_HOME to a temporary test directory');
      }
      await tester.pumpWidget(const app.CrabforgeApp());
      final addProvider = find.byWidgetPredicate((widget) {
        if (widget is! Text) return false;
        return AppLocalizations.supportedLocales.any(
          (locale) => widget.data == lookupAppLocalizations(locale).addProvider,
        );
      });
      final deadline = DateTime.now().add(const Duration(seconds: 30));
      while (addProvider.evaluate().isEmpty &&
          DateTime.now().isBefore(deadline)) {
        await tester.pump(const Duration(milliseconds: 100));
      }
      expect(addProvider, findsOneWidget);
      await tester.pumpAndSettle();
      await tester.runAsync(() async {
        // CI gives each desktop run a temporary data directory and each emulator
        // starts with an empty application sandbox.
        final original = await native.configuration();
        final config = Map<String, dynamic>.from(jsonDecode(original));
        final test = jsonEncode({
          ...config,
          'listen': '127.0.0.1:0',
          'providers': [
            {
              'id': 'smoke-test',
              'models': ['fixture-model'],
              'endpoints': {'chat': 'http://127.0.0.1:1/v1'},
            },
          ],
        });
        await native.saveConfiguration(previous: original, text: test);
        addTearDown(() async {
          await native.setRunning(on_: false);
          await native.saveConfiguration(
            previous: await native.configuration(),
            text: original,
          );
        });
        await native.setRunning(on_: true);
        final status =
            jsonDecode(await native.status()) as Map<String, dynamic>;
        expect(status['running'], isTrue);
        final uri = Uri.parse('http://${status['address']}/v1/models');
        expect(uri.port, isPositive);
        final token = await native.gatewayKey();
        final client = HttpClient();
        try {
          final unauthenticated = await (await client.getUrl(uri)).close();
          expect(unauthenticated.statusCode, HttpStatus.unauthorized);
          await unauthenticated.drain<void>();
          final request = await client.getUrl(uri);
          request.headers.set(HttpHeaders.authorizationHeader, 'Bearer $token');
          final response = await request.close();
          expect(response.statusCode, HttpStatus.ok);
          final catalog = jsonDecode(await utf8.decoder.bind(response).join());
          expect(catalog['object'], 'list');
          final claude = uri.replace(
            path: '/agent/claude/v1/models',
            query: 'limit=1000',
          );
          final denied = await (await client.getUrl(claude)).close();
          expect(denied.statusCode, HttpStatus.unauthorized);
          await denied.drain<void>();
          final discovery = await client.getUrl(claude);
          discovery.headers.set(
            HttpHeaders.authorizationHeader,
            'Bearer $token',
          );
          final discovered = await discovery.close();
          expect(discovered.statusCode, HttpStatus.ok);
          final models = jsonDecode(await utf8.decoder.bind(discovered).join());
          expect(models['data'], catalog['data']);
          expect(
            (models['data'] as List).map((model) => model['id']),
            contains('smoke-test/fixture-model'),
          );
        } finally {
          client.close(force: true);
        }
      });
    },
  );
}
