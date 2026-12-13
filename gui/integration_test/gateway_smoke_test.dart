import 'dart:convert';
import 'dart:io';

import 'package:crabforge/main.dart' as app;
import 'package:crabforge/l10n/app_localizations.dart';
import 'package:crabforge/local_clients.dart';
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
      final loadError = find.byType(SelectableText);
      final deadline = DateTime.now().add(const Duration(seconds: 30));
      while (addProvider.evaluate().isEmpty &&
          loadError.evaluate().isEmpty &&
          DateTime.now().isBefore(deadline)) {
        await tester.pump(const Duration(milliseconds: 100));
      }
      expect(
        addProvider,
        findsOneWidget,
        reason: tester
            .widgetList<SelectableText>(loadError)
            .map((text) => text.data)
            .join('\n'),
      );
      await tester.pumpAndSettle();
      await tester.runAsync(() async {
        // CI gives each desktop run a temporary data directory and each emulator
        // starts with an empty application sandbox.
        final original = await native.configuration();
        final config = Map<String, dynamic>.from(jsonDecode(original));
        final test = jsonEncode({
          ...config,
          'listen': '127.0.0.1:0',
          'agent_windows': {
            'codex': {'*': 3200},
          },
          'model_compact': {'smoke-test/*': 2500},
          'agent_compact_pct': {'codex': 60, 'grok': 80, 'qwen': 65},
          'providers': [
            {
              'id': 'smoke-test',
              'models': ['fixture-model'],
              'model_directory': {
                'fetched_at': 1,
                'available': ['fixture-model'],
                'service_tiers': {
                  'fixture-model': [
                    {'id': 'priority'},
                    {'id': 'ultrafast'},
                  ],
                },
              },
              'endpoints': {'chat': 'http://127.0.0.1:1/v1'},
            },
          ],
        });
        final defaults = await native.changedModelSettings(
          configuration: test,
          id: 'smoke-test/*',
          edit: const native.ModelEdit(
            wire: 'relay/*',
            context: 64000,
            output: 8000,
          ),
        );
        final menu = jsonDecode(defaults) as Map<String, dynamic>;
        menu['providers'][0]['models'].addAll([
          'text-embedding-3-small',
          'picture',
        ]);
        menu['providers'][0]['catalog_specs'] = {
          'picture': {
            'modalities': {
              'output': ['image'],
            },
          },
        };
        menu['groups'] = {
          'chat': ['smoke-test/fixture-model'],
          'images': ['smoke-test/picture'],
        };
        expect(await native.clientModels(configuration: jsonEncode(menu)), [
          'group/chat',
          'smoke-test/fixture-model',
        ]);
        menu['providers'].add({
          'id': 'research',
          'models': ['daily'],
          'model_ids': {'daily': 'gpt-4.1-mini'},
          'endpoints': {'responses': 'https://api.openai.com/v1'},
        });
        expect(await native.searchProviders(configuration: jsonEncode(menu)), [
          'research',
        ]);
        menu['providers'].add({
          'id': 'search-relay',
          'models': ['daily'],
          'searches': true,
          'endpoints': {'anthropic': 'https://relay.example.org'},
        });
        menu['search_apis'] = {
          'exa': {'pick': 'order', 'disabled': true},
        };
        expect(await native.searchProviders(configuration: jsonEncode(menu)), [
          'research',
          'search-relay',
        ]);
        final limits = await native.changedModelSettings(
          configuration: defaults,
          id: 'smoke-test/fixture-model',
          edit: const native.ModelEdit(
            context: 4000,
            alias: 'usage-label',
            wire: 'vendor/testing',
            tier: 'fast',
            agentTiers: {'codex': 'ultrafast'},
          ),
        );
        final details = jsonDecode(
          await native.modelSettings(
            configuration: limits,
            id: 'smoke-test/fixture-model',
          ),
        );
        expect(details['inherited_context'], 64000);
        expect(details['inherited_output'], 8000);
        expect(details['alias'], 'usage-label');
        expect(details['wire'], 'vendor/testing');
        expect(details['tier'], 'priority');
        expect(details['active_tier_limit'], 'ultrafast');
        final ultraOnly = jsonDecode(limits) as Map<String, dynamic>;
        ultraOnly['providers'][0]['model_directory']['service_tiers']['fixture-model'] =
            [
              {'id': 'ultrafast'},
            ];
        final limited = jsonDecode(
          await native.modelSettings(
            configuration: jsonEncode(ultraOnly),
            id: 'smoke-test/fixture-model',
          ),
        );
        expect(limited['active_tier_limit'], 'ultrafast-only');
        expect(limited['offer_apis'], ['auto']);
        if (Platform.isWindows || Platform.isAndroid) {
          final home = Platform.isAndroid
              ? jsonDecode(await native.status())['data_directory'] as String
              : Platform.environment['CRABFORGE_HOME']!;
          if (Platform.isAndroid) {
            expect(home, endsWith('/no_backup/crabforge'));
          }
          final registry = File('$home/routing-plugins.json');
          await registry.create(exclusive: true);
          addTearDown(registry.delete);
          await registry.writeAsString(
            jsonEncode({
              for (final name in ['installed', 'offline'])
                name: {
                  'source': '''
                    export const strategies = {
                      Pick: (_, seats) => seats.map((_, i) => i).reverse()
                    }''',
                  'options': {'local': 'private'},
                  'enabled': name == 'installed',
                  'strategies': ['Pick'],
                },
            }),
          );
          final groups = jsonDecode(
            await native.routeGroups(configuration: limits),
          );
          expect(groups['routing_plugins'], ['installed/Pick']);
          expect(groups.toString(), isNot(contains('private')));
        }
        expect(details['agent_tiers'], {'codex': 'ultrafast'});
        expect(details['inherited_wire'], 'relay/fixture-model');
        await native.saveConfigurationWithProviderKey(
          previous: original,
          text: limits,
          provider: 'smoke-test',
          key: 'local-provider-fixture',
        );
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
          final fixture = (catalog['data'] as List).singleWhere(
            (row) => row['id'] == 'smoke-test/fixture-model',
          );
          expect(fixture['context_window'], 4000);
          expect(fixture['max_output_tokens'], 4000);
          expect(catalog.toString(), isNot(contains('usage-label')));
          final codex = await client.getUrl(
            uri.replace(path: '/v1/codex/models'),
          );
          codex.headers.set(HttpHeaders.authorizationHeader, 'Bearer $token');
          final modelList = jsonDecode(
            await utf8.decoder.bind(await codex.close()).join(),
          );
          final row = (modelList['models'] as List).singleWhere(
            (item) => item['slug'] == 'smoke-test/fixture-model',
          );
          expect(row['context_window'], 3200);
          expect(row['auto_compact_token_limit'], 1500);
          expect(row['additional_speed_tiers'], ['fast']);
          expect(row['service_tiers'][1]['id'], 'ultrafast');
          final search = await client.postUrl(
            uri.replace(path: '/agent/codex/v1/alpha/search'),
          );
          search.headers.set(HttpHeaders.authorizationHeader, 'Bearer $token');
          search.headers.contentType = ContentType.json;
          search.write(
            jsonEncode({
              'model': 'smoke-test/fixture-model',
              'commands': {
                'search_query': [
                  {'q': 'cached search'},
                ],
              },
              'settings': {'external_web_access': false},
            }),
          );
          final searchReply = await search.close();
          expect(searchReply.statusCode, HttpStatus.ok);
          expect(
            searchReply.headers.value(HttpHeaders.cacheControlHeader),
            'no-store',
          );
          final tool = jsonDecode(await utf8.decoder.bind(searchReply).join());
          expect(tool['encrypted_output'], isNull);
          expect(tool['output'], contains('No live search'));
          Future<dynamic> keyAction(
            String action,
            String id, {
            String name = 'Integration',
            List<String> models = const [],
            List<String> accounts = const [],
            String? credential,
            List<String>? mcp,
          }) async => jsonDecode(
            await native.manageGatewayKeys(
              action: action,
              id: id,
              name: name,
              models: models,
              accounts: accounts,
              credential: credential,
              mcp: mcp,
            ),
          );
          final pin =
              (await keyAction('directory', '')).single['pin'] as String;
          await keyAction('group-add', '', accounts: [pin]);
          final groups = await keyAction('group-set', '', accounts: [pin]);
          expect(groups.single['accounts'], [pin]);
          if (!Platform.isAndroid) {
            final backup = File(
              '${Platform.environment['CRABFORGE_HOME']}/groups.crabforge-backup',
            );
            Future<dynamic> transfer(
              String operation, [
              String? revision,
            ]) async => jsonDecode(
              await native.transferAccountGroups(
                operation: operation,
                location: backup.path,
                passphrase: 'local-test-only',
                revision: revision,
              ),
            );
            expect((await transfer('export'))['exported'], 1);
            await keyAction('group-remove', '');
            final preview = await transfer('import');
            expect(preview['localChanges'].single['after'], [pin]);
            expect(await keyAction('groups', ''), isEmpty);
            expect(
              (await transfer('import', preview['revision']))['applied'],
              true,
            );
            await backup.delete();
          }
          const custom = 'local-client-integration';
          final limited = await keyAction(
            'add',
            '',
            credential: custom,
            models: ['none'],
            accounts: ['@Integration'],
            mcp: ['none'],
          );
          expect(limited.containsKey('key'), isFalse);
          expect(limited['suffix'], 'tion');
          final id = limited['id'] as String;
          try {
            await keyAction('issuer', id, name: 'on');
            final temporary = jsonDecode(
              await native.issueGatewayKey(
                request: native.GatewayIssue(
                  name: 'Temporary',
                  issuer: id,
                  ttl: '30m',
                  readOnly: true,
                  models: const [],
                  accounts: const [],
                  mcp: const [],
                ),
              ),
            );
            expect(temporary['issuer'], id);
            expect(temporary['readOnly'], isTrue);
            final status = await client.getUrl(
              uri.resolve('/v1/crabforge/limit'),
            );
            status.headers.set('x-api-key', temporary['key']);
            final active = jsonDecode(
              await utf8.decoder.bind(await status.close()).join(),
            );
            expect(active['mcp'], ['none']);
            expect(active['models'], ['none']);
            await keyAction('remove', temporary['id']);
            await keyAction('issuer', id, name: 'off');
            final updated = jsonDecode(
              await native.gatewayKeyLimit(
                id: limited['id'],
                period: 'week',
                tokens: '25000',
                cost: 4,
                countCache: true,
              ),
            );
            expect(updated['limits'][0]['tokens'], 25000);
            expect(updated['limits'][0]['countCache'], true);
            final probe = await client.getUrl(uri);
            probe.headers.set('x-api-key', custom);
            final filtered = await probe.close();
            expect(filtered.statusCode, HttpStatus.forbidden);
            expect(
              await utf8.decoder.bind(filtered).join(),
              contains('gateway_key_mcp_only'),
            );
            expect(
              (await keyAction('models', id, models: ['all']))['models'],
              isEmpty,
            );
            expect(
              (await keyAction('accounts', id, accounts: ['all']))['accounts'],
              isEmpty,
            );
            expect((await keyAction('mcp', id, mcp: ['all']))['mcp'], isEmpty);
            final unrestricted = await client.getUrl(uri);
            unrestricted.headers.set('x-api-key', custom);
            final full = await unrestricted.close();
            expect(full.statusCode, HttpStatus.ok);
            expect(
              jsonDecode(await utf8.decoder.bind(full).join())['data'],
              catalog['data'],
            );
            await native.gatewayKeyLimit(
              id: id,
              period: 'day',
              countCache: false,
              tokens: '1200',
            );
            Future<dynamic> edit(String op, int number) async => jsonDecode(
              await native.gatewayKeyLimit(
                id: id,
                period: op,
                countCache: false,
                scope: native.GatewayLimitScope(
                  models: const [],
                  index: number,
                ),
              ),
            );
            expect((await edit('reset', 2))['limits'].length, 2);
            expect((await edit('remove', 1))['limits'].single['tokens'], 1200);
            await keyAction('admin', id, name: 'local');
            final adminRequest = await client.getUrl(
              uri.replace(path: '/v1/crabforge/admin/providers'),
            );
            adminRequest.headers.set('x-api-key', custom);
            final providers = await adminRequest.close();
            expect(providers.statusCode, HttpStatus.ok);
            expect(
              await utf8.decoder.bind(providers).join(),
              isNot(contains('local-provider-fixture')),
            );
          } finally {
            await keyAction('remove', id);
            await keyAction('group-remove', '');
          }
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
          if (Platform.isAndroid || Platform.isWindows) {
            await _verifyRoutingPlugin(client, token);
          }
          if (Platform.isWindows) {
            final upstream = await HttpServer.bind(
              InternetAddress.loopbackIPv4,
              0,
            );
            addTearDown(() => upstream.close(force: true));
            final submitted = <Map<String, dynamic>>[];
            upstream.listen((request) async {
              submitted.add(
                jsonDecode(await utf8.decoder.bind(request).join()),
              );
              request.response.headers.contentType = ContentType.json;
              request.response.write(
                jsonEncode({
                  'choices': [
                    {
                      'finish_reason': 'stop',
                      'message': {
                        'role': 'assistant',
                        'content': 'Local result',
                        'annotations': [
                          {
                            'type': 'url_citation',
                            'url_citation': {
                              'url': 'https://example.org/local',
                            },
                          },
                        ],
                      },
                    },
                  ],
                }),
              );
              await request.response.close();
            });
            final desktopConfig = jsonDecode(limits) as Map<String, dynamic>;
            desktopConfig['providers'][0]['endpoints']['chat'] =
                'http://127.0.0.1:${upstream.port}/v1';
            desktopConfig['providers'].add({
              'id': 'search-relay',
              'models': ['daily'],
              'searches': true,
              'endpoints': {
                'responses': 'http://127.0.0.1:${upstream.port}/v1',
              },
            });
            await native.saveConfiguration(
              previous: await native.configuration(),
              text: jsonEncode({...desktopConfig, 'listen': status['address']}),
            );
            final directory = await Directory.systemTemp.createTemp(
              'crabforge-client-',
            );
            addTearDown(() => directory.delete(recursive: true));
            final saved = jsonDecode(
              await native.saveMcpLibraryServer(
                name: 'fixture',
                source: jsonEncode({
                  'transport': 'stdio',
                  'command': 'fixture-command',
                }),
              ),
            );
            final assigned = jsonDecode(
              await native.assignMcpLibraryServer(
                name: 'fixture',
                project: directory.path,
                agent: 'claude',
                enabled: true,
                revision: saved['servers'].single['revision'],
              ),
            );
            final projectFile = File('${directory.path}/.mcp.json');
            expect(
              await projectFile.readAsString(),
              contains('fixture-command'),
            );
            for (final enabled in [true, false]) {
              final previous = await native.configuration();
              await native.saveConfiguration(
                previous: previous,
                text: jsonEncode({
                  ...jsonDecode(previous) as Map,
                  'mcp_router': enabled,
                  'web_search': 'smoke-test/fixture-model',
                  'search_all': enabled,
                  'searcher_then': ['provider:offline'],
                  'search_api_plan': 'exa',
                  'search_first': 'api',
                  'search_apis': {
                    'exa': {'disabled': true, 'pick': 'order'},
                  },
                  'search_count': 8,
                }),
              );
              final updated = jsonDecode(await native.configuration());
              expect(updated['web_search'], 'smoke-test/fixture-model');
              expect(updated['search_all'] ?? false, enabled);
              expect(updated['searcher_then'], ['provider:offline']);
              expect(updated['search_api_plan'], 'exa');
              expect(updated['search_first'], 'api');
              expect(updated['search_apis']['exa']['disabled'], isTrue);
              expect(updated['search_count'], 8);
              final text = await projectFile.readAsString();
              final servers = jsonDecode(text)['mcpServers'] as Map;
              expect(servers.keys.single, enabled ? 'crabforge' : 'fixture');
              if (enabled) {
                await native.setRunning(on_: true);
                try {
                  final list = await client.postUrl(
                    uri.replace(path: '/mcp/crabforge/web-search'),
                  );
                  list.headers.set(
                    HttpHeaders.authorizationHeader,
                    'Bearer $token',
                  );
                  list.write(
                    jsonEncode({
                      'jsonrpc': '2.0',
                      'id': 1,
                      'method': 'tools/list',
                    }),
                  );
                  final result = jsonDecode(
                    await utf8.decoder.bind(await list.close()).join(),
                  );
                  final tools = result['result']['tools'] as List;
                  expect(tools.map((tool) => tool['name']), [
                    'web_search',
                    'web_fetch',
                  ]);
                  expect(
                    tools
                        .first['inputSchema']['properties']['count']['default'],
                    8,
                  );
                  final live = await client.postUrl(
                    uri.replace(path: '/v1/alpha/search'),
                  );
                  live.headers.set(
                    HttpHeaders.authorizationHeader,
                    'Bearer $token',
                  );
                  live.headers.contentType = ContentType.json;
                  live.write(
                    jsonEncode({
                      'model': 'search-relay/daily',
                      'commands': {
                        'search_query': [
                          {'q': 'local lookup'},
                        ],
                      },
                    }),
                  );
                  final resultText = jsonDecode(
                    await utf8.decoder.bind(await live.close()).join(),
                  );
                  expect(
                    resultText['output'],
                    contains('https://example.org/local'),
                  );
                  expect(submitted.single['model'], 'vendor/testing');
                  expect(submitted.single['web_search_options'], isNotNull);
                  expect(
                    submitted.single['messages'].last['content'],
                    'local lookup',
                  );
                } finally {
                  await native.setRunning(on_: false);
                }
                expect(text, contains('/mcp/crabforge/hub/claude/'));
                expect(text, contains('CRABFORGE_GATEWAY_KEY'));
                expect(text, isNot(contains(token)));
              }
            }
            await native.removeMcpLibraryServer(
              name: 'fixture',
              revision: assigned['servers'].single['revision'],
            );
            final desktop = await native.configureGatewayClient(
              client: 'antigravity',
              model: 'smoke-test/fixture-model',
              file: '${directory.path}/antigravity.json',
            );
            final appSettings = jsonDecode(await File(desktop).readAsString());
            expect(appSettings['gateway']['wireProtocol'], 'openai');
            expect(appSettings['gateway']['apiKey'], isNull);
            expect(
              appSettings['models']['defaultModelId'],
              'smoke-test/fixture-model',
            );
            final source = Uri.parse(
              appSettings['models']['listSource'] as String,
            );
            expect(source.path, '/agent/antigravity/v1/models');
            expect(source.queryParameters['start'], 'smoke-test/fixture-model');
            final relay = await HttpServer.bind(
              InternetAddress.loopbackIPv4,
              0,
            );
            relay.listen((request) async {
              request.response.headers.contentType = ContentType.json;
              request.response.write(
                jsonEncode({
                  'data': [
                    for (final level in ['low', 'High'])
                      {'id': 'nova-4-$level'},
                  ],
                }),
              );
              await request.response.close();
            });
            try {
              final previous = await native.configuration();
              final preview = jsonDecode(
                await native.discoverModelCatalog(
                  endpoints: jsonEncode({
                    'chat': 'http://127.0.0.1:${relay.port}/v1',
                  }),
                  keyEnv: '',
                  inlineKey: 'private-fixture',
                  remoteGateway: false,
                  providerId: 'smoke-test',
                ),
              );
              expect(preview['models'], ['nova-4']);
              expect(preview['model_variants']['nova-4']['ids'], [
                'nova-4-low',
                'nova-4-High',
              ]);
              expect(
                preview['model_directory']['available'],
                unorderedEquals(['nova-4', 'nova-4-low', 'nova-4-High']),
              );
              expect(preview.toString(), isNot(contains('private-fixture')));
              expect(await native.configuration(), previous);
            } finally {
              await relay.close(force: true);
            }
            for (final (id, file) in [
              ('grok', 'config.toml'),
              ('qwen', 'settings.json'),
            ]) {
              final path = await native.configureGatewayClient(
                client: id,
                model: 'smoke-test/fixture-model',
                file: '${directory.path}/$file',
              );
              final text = await File(path).readAsString();
              expect(text, isNot(contains(token)));
              expect(text, contains('CRABFORGE_GATEWAY_KEY'));
              expect(text, contains('/agent/$id/v1'));
              if (id == 'grok') {
                expect(text, contains('auto_compact_threshold_percent = 50'));
              } else {
                final row = jsonDecode(text) as Map;
                if (row.containsKey('providers')) {
                  expect(
                    row['model']['name'],
                    'crabforge/smoke-test/fixture-model',
                  );
                  expect(row['context'], isNull);
                } else {
                  expect(row['context']['autoCompactThreshold'], 0.65);
                  expect(row['model']['name'], 'smoke-test/fixture-model');
                }
              }
            }
          }
        } finally {
          client.close(force: true);
        }
      });
      final codexHome = Platform.environment['CODEX_HOME'];
      if (Platform.isWindows &&
          codexHome == '${Platform.environment['CRABFORGE_HOME']}/codex') {
        await _codexSetup(tester, codexHome!);
      }
    },
  );
}

// Loading the registry alone does not start QuickJS. A real group request
// must reach the second model first, even on a cross-compiled Android build.
Future<void> _verifyRoutingPlugin(HttpClient client, String token) async {
  await native.setRunning(on_: false);
  final server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
  final models = <String>[];
  server.listen((request) async {
    final body = jsonDecode(await utf8.decoder.bind(request).join());
    models.add(body['model'] as String);
    request.response.headers.contentType = ContentType.json;
    request.response.write(
      jsonEncode({
        'model': body['model'],
        'choices': [
          {
            'finish_reason': 'stop',
            'message': {'role': 'assistant', 'content': 'OK'},
          },
        ],
      }),
    );
    await request.response.close();
  });
  try {
    await native.saveConfiguration(
      previous: await native.configuration(),
      text: jsonEncode({
        'listen': '127.0.0.1:0',
        'providers': [
          {
            'id': 'smoke-test',
            'models': ['first', 'second'],
            'endpoints': {'chat': 'http://127.0.0.1:${server.port}/v1'},
          },
        ],
        'groups': {
          'probe': ['smoke-test/first', 'smoke-test/second'],
        },
        'group_quota': {'probe': 'installed/Pick'},
      }),
    );
    await native.setRunning(on_: true);
    final address = jsonDecode(await native.status())['address'];
    final request = await client.postUrl(
      Uri.parse('http://$address/v1/chat/completions'),
    );
    request.headers.set(HttpHeaders.authorizationHeader, 'Bearer $token');
    request.headers.contentType = ContentType.json;
    request.write(
      jsonEncode({
        'model': 'group/probe',
        'messages': [
          {'role': 'user', 'content': 'test'},
        ],
      }),
    );
    final response = await request.close().timeout(const Duration(seconds: 15));
    final body = await utf8.decoder.bind(response).join();
    expect(response.statusCode, HttpStatus.ok, reason: body);
    expect(models, ['second']);
  } finally {
    await server.close(force: true);
    await native.setRunning(on_: false);
  }
}

Future<void> _codexSetup(WidgetTester tester, String home) async {
  final token = await native.gatewayKey();
  await tester.pumpWidget(
    const MaterialApp(
      localizationsDelegates: AppLocalizations.localizationsDelegates,
      home: QuickClientSetup(
        providers: {},
        models: ['smoke-test/fixture-model'],
        root: null,
        canAdd: false,
        running: false,
        fixedPort: true,
      ),
    ),
  );
  final configure = find.byKey(const ValueKey('configure-codex'));
  final field = find.byKey(const ValueKey('codex-web-run'));
  expect(configure, findsOneWidget);
  final strings = AppLocalizations.of(tester.element(configure));
  for (final (choice, expected) in [
    (strings.codexWebRunLive, 'live'),
    (null, 'live'),
    (strings.codexWebRunCached, 'cached'),
    (strings.disabled, 'disabled'),
  ]) {
    await tester.ensureVisible(configure);
    await tester.pumpAndSettle();
    await tester.tap(configure);
    await tester.pumpAndSettle();
    expect(tester.state<FormFieldState<String>>(field).value, '');
    if (choice != null) {
      await tester.ensureVisible(field);
      await tester.tap(field);
      await tester.pumpAndSettle();
      await tester.tap(find.text(choice).last);
      await tester.pumpAndSettle();
    }
    final dialog = find.ancestor(of: field, matching: find.byType(AlertDialog));
    await tester.tap(
      find.descendant(
        of: dialog,
        matching: find.widgetWithText(FilledButton, strings.configureClient),
      ),
    );
    await tester.pumpAndSettle();
    expect(field, findsNothing);
    final path = tester
        .widget<SelectableText>(find.byType(SelectableText))
        .data!;
    final file = File(path);
    expect(await FileSystemEntity.identical(file.parent.path, home), isTrue);
    final profile = await file.readAsString();
    expect(profile, contains('web_search = "$expected"'));
    expect(
      profile.contains('x-openai-actor-authorization'),
      expected != 'disabled',
    );
    expect(profile, isNot(contains(token)));
    final close = MaterialLocalizations.of(
      tester.element(find.byType(SelectableText)),
    ).closeButtonLabel;
    await tester.tap(find.widgetWithText(TextButton, close).last);
    await tester.pumpAndSettle();
  }
}
