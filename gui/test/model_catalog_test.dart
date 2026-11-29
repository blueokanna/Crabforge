import 'package:crabforge/collection_view.dart';
import 'package:crabforge/integration_icon.dart';
import 'package:crabforge/l10n/app_localizations.dart';
import 'package:crabforge/main.dart';
import 'package:crabforge/material_symbols.dart';
import 'package:flutter/material.dart';
import 'package:flutter_svg/flutter_svg.dart';
import 'package:flutter_test/flutter_test.dart';

Finder artwork(String file) => find.byWidgetPredicate(
  (widget) =>
      widget is SvgPicture &&
      widget.bytesLoader is SvgAssetLoader &&
      (widget.bytesLoader as SvgAssetLoader).assetName == 'brands/$file',
);

void main() {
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
