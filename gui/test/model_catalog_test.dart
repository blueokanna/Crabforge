import 'package:crabforge/client_compaction.dart';
import 'package:crabforge/collection_view.dart';
import 'package:crabforge/integration_icon.dart';
import 'package:crabforge/l10n/app_localizations.dart';
import 'package:crabforge/main.dart';
import 'package:crabforge/material_symbols.dart';
import 'package:crabforge/model_picker.dart';
import 'package:crabforge/model_limits.dart';
import 'package:crabforge/model_prices.dart';
import 'package:crabforge/provider_limits.dart';
import 'package:crabforge/provider_rates.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_svg/flutter_svg.dart';
import 'package:flutter_test/flutter_test.dart';

Finder artwork(String file) => find.byWidgetPredicate(
  (widget) =>
      widget is SvgPicture &&
      widget.bytesLoader is SvgAssetLoader &&
      (widget.bytesLoader as SvgAssetLoader).assetName == 'brands/$file',
);

void main() {
  testWidgets(
    'Provider limits preserve explicit zero and independent account overrides across resize',
    (tester) async {
      addTearDown(() => tester.binding.setSurfaceSize(null));
      Map<String, dynamic>? saved;
      await tester.pumpWidget(
        MaterialApp(
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          home: Builder(
            builder: (context) => TextButton(
              onPressed: () async {
                saved = await showDialog<Map<String, dynamic>>(
                  context: context,
                  builder: (_) => const ProviderLimits(
                    provider: {
                      'id': 'pool',
                      'subscription_plugin': 'native',
                      'max_accounts': 3,
                      'account_concurrency': {'old': 2, 'full': 1},
                    },
                    accounts: ['full', 'max_concurrency'],
                  ),
                );
              },
              child: const Text('Open'),
            ),
          ),
        ),
      );
      await tester.tap(find.text('Open'));
      await tester.pumpAndSettle();
      Future<void> edit(String key, String value) async {
        final field = find.byKey(ValueKey(key));
        await tester.ensureVisible(field);
        await tester.enterText(field, value);
        await tester.pumpAndSettle();
      }

      await edit('provider-limit-max_concurrency', '0');
      await tester.binding.setSurfaceSize(const Size(390, 680));
      await tester.pumpAndSettle();
      await edit('provider-limit-max_accounts', '');
      await edit('account-limit-full', '');
      await edit('account-limit-max_concurrency', '0');
      await tester.tap(find.widgetWithText(FilledButton, 'Save'));
      await tester.pumpAndSettle();
      expect(saved, {
        'id': 'pool',
        'subscription_plugin': 'native',
        'max_concurrency': 0,
        'account_concurrency': {'old': 2, 'max_concurrency': 0},
      });
    },
  );
  testWidgets(
    'Shared and client policies retain independent overrides on a narrow screen',
    (tester) async {
      await tester.binding.setSurfaceSize(const Size(390, 680));
      addTearDown(() => tester.binding.setSurfaceSize(null));
      Map<String, dynamic>? saved;
      const config = {
        'compact': 400000,
        'agent_compact': {'codex': 'off', 'claude': 150000, 'grok': 300000},
        'agent_compact_pct': {'claude': 75},
        'agent_windows': {
          'codex': {'*': 800000, 'group/review': 160000},
          'pi': {'p/m': 90000},
        },
        'model_compact': {'p/*': 50000},
      };
      await tester.pumpWidget(
        MaterialApp(
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          home: Scaffold(
            body: Builder(
              builder: (context) => TextButton(
                onPressed: () async {
                  saved = await showDialog<Map<String, dynamic>>(
                    context: context,
                    builder: (_) =>
                        const ClientCompaction(config: config, agents: []),
                  );
                },
                child: const Text('Open'),
              ),
            ),
          ),
        ),
      );
      await tester.tap(find.text('Open'));
      await tester.pumpAndSettle();
      final save = find.widgetWithText(FilledButton, 'Save');
      Future<void> enter(String key, String value) async {
        final field = find.byKey(ValueKey(key));
        await tester.ensureVisible(field);
        await tester.enterText(field, value);
        await tester.pumpAndSettle();
      }

      await enter('compact-shared', '0');
      expect(tester.widget<FilledButton>(save).onPressed, isNull);
      await enter('compact-shared', '300k');
      await enter('percent-claude', '');
      for (final raw in ['101', '0', '65.5']) {
        await enter('percent-codex', raw);
        expect(tester.widget<FilledButton>(save).onPressed, isNull);
      }
      await enter('percent-codex', '100');
      await enter('percent-grok', '65');
      expect(find.byKey(const ValueKey('policy-qwen')), findsNothing);
      await enter('percent-qwen', '0');
      expect(tester.widget<FilledButton>(save).onPressed, isNull);
      await enter('percent-qwen', '80');
      final dropdown = find.byKey(const ValueKey('policy-claude'));
      await tester.ensureVisible(dropdown);
      await tester.tap(dropdown);
      await tester.pumpAndSettle();
      await tester.tap(find.text('Shared policy').hitTestable().last);
      await tester.pumpAndSettle();
      final windows = find.text('Client context windows');
      await tester.ensureVisible(windows);
      await tester.tap(windows);
      await tester.pumpAndSettle();
      await enter('client-limit-codex', '');
      await enter('client-limit-pi', '250k');
      await tester.tap(save);
      await tester.pumpAndSettle();
      expect(saved?['compact'], 300000);
      expect(saved?['agent_compact'], {'codex': 'off', 'grok': 300000});
      expect(saved?['agent_compact_pct'], {
        'codex': 100,
        'grok': 65,
        'qwen': 80,
      });
      expect(saved?['agent_windows'], {
        'codex': {'group/review': 160000},
        'pi': {'p/m': 90000, '*': 250000},
      });
      expect(saved?['model_compact'], config['model_compact']);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'Token limits inherit individually and alias validation keeps edits open',
    (tester) async {
      await tester.binding.setSurfaceSize(const Size(390, 680));
      addTearDown(() => tester.binding.setSurfaceSize(null));
      LimitEdit? result;
      await tester.pumpWidget(
        MaterialApp(
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          home: Scaffold(
            body: Builder(
              builder: (context) => TextButton(
                onPressed: () => showDialog<String>(
                  context: context,
                  builder: (_) => ModelLimits(
                    model: 'p/vendor/a',
                    settings: const {
                      'source': 'a',
                      'context': 8192,
                      'inherited_context': 16000,
                      'alias': 'b',
                    },
                    apply: (edit) async {
                      if (edit.alias == 'a') {
                        throw StateError('usage alias cycle');
                      }
                      result = edit;
                      return 'ok';
                    },
                  ),
                ),
                child: const Text('Open'),
              ),
            ),
          ),
        ),
      );
      await tester.tap(find.text('Open'));
      await tester.pumpAndSettle();
      final fields = find.byType(TextField);
      final save = find.widgetWithText(FilledButton, 'Save');
      await tester.enterText(fields.first, '');
      await tester.pumpAndSettle();
      expect(find.text('16000'), findsOneWidget);
      for (final raw in [
        '0',
        '4294967296',
        '18446744073709552m',
        '-1',
        '0.5k',
      ]) {
        await tester.enterText(fields.at(1), raw);
        await tester.pump();
        expect(tester.widget<FilledButton>(save).onPressed, isNull);
      }
      await tester.enterText(fields.at(1), '8K');
      await tester.enterText(
        find.byKey(const ValueKey('client-limit-compact')),
        '150k',
      );
      final windows = find.text('Client context windows');
      await tester.ensureVisible(windows);
      await tester.tap(windows);
      await tester.pumpAndSettle();
      final codex = find.byKey(const ValueKey('client-limit-codex'));
      await tester.enterText(codex, '0');
      await tester.pump();
      expect(tester.widget<FilledButton>(save).onPressed, isNull);
      await tester.enterText(codex, '300k');
      await tester.ensureVisible(windows);
      await tester.tap(windows);
      await tester.pumpAndSettle();
      await tester.enterText(fields.last, 'a');
      await tester.pumpAndSettle();
      await tester.tap(save);
      await tester.pumpAndSettle();
      expect(find.textContaining('usage alias cycle'), findsOneWidget);
      await tester.enterText(fields.last, '');
      await tester.pumpAndSettle();
      await tester.tap(save);
      await tester.pumpAndSettle();
      expect(result?.window, isNull);
      expect(result?.output, 8000);
      expect(result?.alias, '');
      expect(result?.clients.windows, {'codex': 300000});
      expect(result?.clients.compact, 150000);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'UTC windows validate, retain weekday and model scope and can be reordered',
    (tester) async {
      final key = GlobalKey<ProviderRatesState>();
      await tester.pumpWidget(
        MaterialApp(
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          home: Scaffold(
            body: ProviderRates(
              key: key,
              provider: const {
                'price_rate': 0.8,
                'rate_windows': [
                  {'start': '03:00', 'end': '04:00', 'rate': 2},
                ],
              },
            ),
          ),
        ),
      );
      await tester.tap(find.text('Rate window (UTC)'));
      await tester.pumpAndSettle();
      final fields = find.descendant(
        of: find.byType(AlertDialog),
        matching: find.byType(TextFormField),
      );
      final save = find.widgetWithText(FilledButton, 'Save');
      for (final time in ['25:00', '06:00']) {
        await tester.enterText(fields.first, time);
        await tester.pump();
        expect(tester.widget<FilledButton>(save).onPressed, isNull);
      }
      await tester.enterText(fields.first, '23:30');
      await tester.enterText(fields.at(2), '0,75');
      await tester.enterText(fields.last, 'm\nm\n n ');
      await tester.tap(find.byType(FilterChip).last);
      await tester.pumpAndSettle();
      await tester.tap(save);
      await tester.pumpAndSettle();
      await tester.tap(find.byIcon(CrabforgeSymbols.arrowUpward));
      await tester.pumpAndSettle();
      expect(key.currentState!.settings, {
        'price_rate': 0.8,
        'rate_windows': [
          {
            'start': '23:30',
            'end': '06:00',
            'rate': 0.75,
            'days': [7],
            'models': ['m', 'n'],
          },
          {'start': '03:00', 'end': '04:00', 'rate': 2},
        ],
      });
    },
  );

  testWidgets(
    'Editing rates rejects invalid input and keeps missing cache rates unset',
    (tester) async {
      PriceEdit? saved;
      await tester.binding.setSurfaceSize(const Size(390, 640));
      addTearDown(() => tester.binding.setSurfaceSize(null));
      await tester.pumpWidget(
        MaterialApp(
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          home: Scaffold(
            body: Builder(
              builder: (context) => TextButton(
                onPressed: () async {
                  saved = await showDialog<PriceEdit>(
                    context: context,
                    builder: (_) => const ModelPrices(
                      model: 'p/m',
                      prices: {'input': 2, 'output': 3},
                      catalog: {'input': 0.29, 'output': 5, 'cache_read': 0.1},
                    ),
                  );
                },
                child: const Text('Edit rates'),
              ),
            ),
          ),
        ),
      );
      await tester.tap(find.text('Edit rates'));
      await tester.pumpAndSettle();
      final save = find.widgetWithText(FilledButton, 'Save');
      expect(find.textContaining('Catalog rates · Input 0.29'), findsOneWidget);
      final input = find.widgetWithText(TextField, 'Input');
      for (final value in ['-1', 'NaN', 'Infinity', '1e10', '']) {
        await tester.enterText(input, value);
        await tester.pump();
        expect(tester.widget<FilledButton>(save).onPressed, isNull);
      }
      await tester.enterText(input, '0,75');
      await tester.enterText(find.widgetWithText(TextField, 'Cache read'), '0');
      await tester.pumpAndSettle();
      await tester.tap(save);
      await tester.pumpAndSettle();
      expect(saved!.prices, {'input': 0.75, 'output': 3, 'cache_read': 0});
      expect(saved!.tiers, isEmpty);
      await tester.tap(find.text('Edit rates'));
      await tester.pumpAndSettle();
      final add = find.text('Long-context price');
      await tester.ensureVisible(add);
      await tester.pumpAndSettle();
      await tester.tap(add);
      await tester.pumpAndSettle();
      await tester.enterText(
        find.widgetWithText(TextField, 'Input tokens above'),
        '272000',
      );
      await tester.enterText(find.widgetWithText(TextField, 'Input').last, '4');
      await tester.enterText(
        find.widgetWithText(TextField, 'Output').last,
        '8',
      );
      await tester.enterText(
        find.widgetWithText(TextField, 'Cache write (1 hour)').last,
        '7',
      );
      await tester.pumpAndSettle();
      await tester.tap(save.last);
      await tester.pumpAndSettle();
      await tester.tap(save);
      await tester.pumpAndSettle();
      expect(saved!.tiers.single, {
        'above': 272000,
        'prices': {'input': 4, 'output': 8, 'cache_write_1h': 7},
      });
    },
  );

  testWidgets(
    'Model picker searches a large catalog, restores focus and supports an empty choice',
    (tester) async {
      await tester.binding.setSurfaceSize(const Size(360, 560));
      addTearDown(() => tester.binding.setSurfaceSize(null));
      final models = List.generate(10000, (index) => 'provider/model-$index');
      String selection = models.first;
      await tester.pumpWidget(
        MaterialApp(
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          home: Scaffold(
            body: StatefulBuilder(
              builder: (context, setState) => ModelPickerField(
                label: 'Web model',
                value: selection,
                noneLabel: 'Off',
                models: models,
                onSelected: (id) => setState(() => selection = id),
              ),
            ),
          ),
        ),
      );
      final field = find.widgetWithText(OutlinedButton, 'Web model');
      Future<void> open() async {
        await tester.tap(field);
        await tester.pumpAndSettle();
      }

      await open();
      expect(find.byType(ListTile).evaluate().length, lessThan(25));
      expect(find.text(models.last), findsNothing);
      await tester.enterText(find.byType(TextField), 'no match');
      await tester.pump();
      expect(find.text('No matching models'), findsOneWidget);
      await tester.enterText(find.byType(TextField), '  MODEL-9999 ');
      await tester.pump();
      expect(find.widgetWithText(ListTile, models.last), findsOneWidget);
      await tester.testTextInput.receiveAction(TextInputAction.search);
      await tester.pumpAndSettle();
      expect(selection, models.last);
      await open();
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await tester.pumpAndSettle();
      expect(find.byType(TextField), findsNothing);
      expect(selection, models.last);
      await open();
      await tester.tap(find.widgetWithText(ListTile, 'Off'));
      await tester.pumpAndSettle();
      expect(selection, isEmpty);
      expect(find.widgetWithText(OutlinedButton, 'Off'), findsOneWidget);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets('Model search and actions survive layout changes', (
    tester,
  ) async {
    await tester.binding.setSurfaceSize(const Size(380, 600));
    addTearDown(() => tester.binding.setSurfaceSize(null));
    String? edited;
    bool grid = false;
    await tester.pumpWidget(
      MaterialApp(
        localizationsDelegates: AppLocalizations.localizationsDelegates,
        home: Scaffold(
          body: StatefulBuilder(
            builder: (context, setState) => ModelCatalog(
              grid: grid,
              onToggle: () => setState(() => grid = !grid),
              providers: const [
                {
                  'id': 'relay',
                  'models': ['gpt-example', 'other'],
                },
              ],
              groupRefs: const {'parent': 'group/parent'},
              canEdit: true,
              onEdit: (_) {},
              onGroup: (id) => edited = id,
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();
    await tester.enterText(find.byType(TextField), 'GPT');
    await tester.tap(find.byTooltip('Grid view'));
    await tester.pumpAndSettle();
    expect(find.byType(GridView), findsOneWidget);
    expect(find.text('relay/gpt-example'), findsOneWidget);
    expect(artwork('openai.svg'), findsOneWidget);
    await tester.enterText(find.byType(TextField), 'GROUP/PARENT');
    await tester.pumpAndSettle();
    expect(find.text('group/parent'), findsOneWidget);
    expect(find.byIcon(CrabforgeSymbols.accountTree), findsOneWidget);
    await tester.tap(find.byIcon(CrabforgeSymbols.edit));
    expect(edited, 'parent');
    await tester.binding.setSurfaceSize(const Size(1200, 750));
    await tester.tap(find.byTooltip('List view'));
    await tester.pumpAndSettle();
    expect(find.byType(ListView), findsOneWidget);
    expect(find.text('group/parent'), findsOneWidget);
  });

  testWidgets('Model artwork follows the model family and relay site', (
    tester,
  ) async {
    addTearDown(() => tester.binding.setSurfaceSize(null));
    for (final (width, grid) in [(400.0, false), (1200.0, true)]) {
      await tester.binding.setSurfaceSize(Size(width, 900));
      await tester.pumpWidget(
        MaterialApp(
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          home: Scaffold(
            body: ModelCatalog(
              providers: const [
                {
                  'id': 'openrouter',
                  'models': [
                    'perplexity/sonar-pro',
                    'global.anthropic.claude-sonnet-4',
                    'google/gemini-3.5-flash',
                    'google/gemma-3-4b',
                    'custom-sonar',
                  ],
                },
                {
                  'id': 'research',
                  'web_site': 'perplexity',
                  'models': [
                    'perplexity-web',
                    'gpt-6.2-sol',
                    'nemotron-3.5-super-vl',
                  ],
                },
                {
                  'id': 'chatgpt-web',
                  'web_site': 'chatgpt',
                  'models': ['chatgpt-web'],
                },
                {
                  'id': 'offline',
                  'offline_gguf': 'Qwen3-4B-Q4_K_M.gguf',
                  'models': ['Qwen3-4B-Q4_K_M'],
                },
              ],
              groupRefs: const {},
              canEdit: true,
              grid: grid,
              onToggle: null,
              onEdit: (_) {},
              onGroup: (_) {},
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();
      Finder tile(String id) => find.ancestor(
        of: find.text(id),
        matching: find.byType(CollectionTile),
      );
      expect(
        find.descendant(
          of: tile('openrouter/custom-sonar'),
          matching: find.byIcon(CrabforgeSymbols.memory),
        ),
        findsOneWidget,
      );
      final scrollable = find
          .descendant(
            of: find.byType(grid ? GridView : ListView),
            matching: find.byType(Scrollable),
          )
          .first;
      for (final (id, file) in [
        ('openrouter/perplexity/sonar-pro', 'perplexity-color.svg'),
        ('openrouter/global.anthropic.claude-sonnet-4', 'claude-color.svg'),
        ('openrouter/google/gemini-3.5-flash', 'gemini-color.svg'),
        ('openrouter/google/gemma-3-4b', 'gemma-color.svg'),
        ('research/perplexity-web', 'perplexity-color.svg'),
        ('research/gpt-6.2-sol', 'openai.svg'),
        ('research/nemotron-3.5-super-vl', 'nvidia-color.svg'),
        ('chatgpt-web/chatgpt-web', 'openai.svg'),
        ('offline/Qwen3-4B-Q4_K_M', 'qwen-color.svg'),
      ]) {
        await tester.scrollUntilVisible(tile(id), 160, scrollable: scrollable);
        expect(
          find.descendant(of: tile(id), matching: artwork(file)),
          findsOneWidget,
        );
      }
    }
  });

  testWidgets('Provider and client entries display their bundled logos', (
    tester,
  ) async {
    await tester.pumpWidget(
      MaterialApp(
        home: Row(
          children: const [
            IntegrationIcon.provider('chatgpt', web: true),
            IntegrationIcon.provider('perplexity', web: true),
            IntegrationIcon.client('opencode'),
            IntegrationIcon.client('codex'),
            IntegrationIcon.client('claude'),
            IntegrationIcon.client('dsh'),
            IntegrationIcon.client('workbuddy'),
            IntegrationIcon.client('kirocrew'),
            IntegrationIcon.client('trae-cn'),
            IntegrationIcon.client('vscodium'),
          ],
        ),
      ),
    );
    await tester.pumpAndSettle();
    for (final file in [
      'openai.svg',
      'perplexity-color.svg',
      'opencode.svg',
      'codex-color.svg',
      'claudecode-color.svg',
      'deepseek-color.svg',
      'workbuddy-color.svg',
      'kiro-color.svg',
      'trae-color.svg',
      'vscodium-color.svg',
    ]) {
      expect(artwork(file), findsOneWidget);
    }
  });
}
