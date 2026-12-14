import 'dart:typed_data';
import 'dart:ui' show Tristate;

import 'package:crabforge/appearance.dart';
import 'package:crabforge/material_symbols.dart';
import 'package:crabforge/workspace.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('Font choices apply across Material text roles', () {
    expect(WorkspaceFont.fromPreference(''), WorkspaceFont.googleSans);
    expect(
      WorkspaceFont.fromPreference('harmonyos-sans-sc'),
      WorkspaceFont.harmonyOs,
    );
    for (final font in WorkspaceFont.values) {
      for (final brightness in Brightness.values) {
        final theme = workspaceTheme(brightness, font);
        expect(theme.textTheme.bodyMedium!.fontFamily, font.family);
        expect(theme.textTheme.headlineLarge!.fontFamily, font.family);
        expect(theme.textTheme.labelLarge!.fontFamilyFallback, font.fallback);
      }
    }
    expect(
      WorkspaceFont.googleSans.fallback.first,
      WorkspaceFont.harmonyOs.family,
    );
  });

  test('Opaque Windows accent generates Expressive light and dark schemes', () {
    final seed = ByteData(4)..setUint32(0, 0xff0067c0, Endian.little);
    final accent = decodeSystemAccent(seed);
    expect(accent, const Color(0xff0067c0));
    expect(decodeSystemAccent(ByteData(3)), isNull);
    expect(decodeSystemAccent(ByteData(4)), isNull);
    for (final brightness in Brightness.values) {
      for (final highContrast in [false, true]) {
        final theme = workspaceTheme(
          brightness,
          WorkspaceFont.googleSans,
          accent: accent,
          highContrast: highContrast,
        );
        expect(theme.useMaterial3, isTrue);
        expect(
          theme.colorScheme,
          ColorScheme.fromSeed(
            seedColor: accent!,
            brightness: brightness,
            dynamicSchemeVariant: DynamicSchemeVariant.expressive,
            contrastLevel: highContrast ? 1 : 0,
          ),
        );
      }
    }
    expect(CrabforgeSymbols.formatSize.fontFamily, 'Material Symbols Rounded');
    expect(CrabforgeSymbols.formatSize.fontPackage, 'crabforge_assets');
  });

  testWidgets('Desktop navigation and focus keep contrast across themes', (
    tester,
  ) async {
    double contrast(Color foreground, Color background) {
      final a = foreground.computeLuminance() + .05;
      final b = background.computeLuminance() + .05;
      return a > b ? a / b : b / a;
    }

    for (final brightness in Brightness.values) {
      for (final high in [false, true]) {
        for (final accent in [null, const Color(0xff0067c0)]) {
          final theme = workspaceTheme(
            brightness,
            WorkspaceFont.googleSans,
            accent: accent,
            highContrast: high,
            reduceMotion: true,
          );
          final drawer = theme.navigationDrawerTheme;
          final bar = theme.navigationBarTheme;
          for (final states in [
            <WidgetState>{},
            {WidgetState.selected},
          ]) {
            final selected = states.contains(WidgetState.selected);
            final background = selected
                ? drawer.indicatorColor!
                : drawer.backgroundColor!;
            final text = drawer.labelTextStyle!.resolve(states)!;
            final barText = bar.labelTextStyle!.resolve(states)!;
            expect(
              contrast(text.color!, background),
              greaterThanOrEqualTo(4.5),
            );
            expect(
              contrast(barText.color!, bar.backgroundColor!),
              greaterThanOrEqualTo(4.5),
            );
          }
          final style = theme.outlinedButtonTheme.style!;
          final focus = style.side!.resolve({WidgetState.focused})!;
          expect(
            contrast(focus.color, theme.colorScheme.surface),
            greaterThanOrEqualTo(3),
          );
          expect(
            style.side!.resolve({WidgetState.disabled, WidgetState.focused}),
            isNull,
          );
          expect(style.animationDuration, Duration.zero);
        }
      }
    }
  }, variant: TargetPlatformVariant.only(TargetPlatform.windows));

  testWidgets('Sidebar keeps secondary pages keyboard accessible at 200%', (
    tester,
  ) async {
    final page = ValueNotifier(0);
    addTearDown(page.dispose);
    await tester.pumpWidget(
      MaterialApp(
        theme: workspaceTheme(Brightness.dark, WorkspaceFont.googleSans),
        home: Scaffold(
          body: MediaQuery(
            data: const MediaQueryData(
              textScaler: TextScaler.linear(2),
              disableAnimations: true,
            ),
            child: ValueListenableBuilder<int>(
              valueListenable: page,
              builder: (context, index, _) => WorkspaceSidebar(
                pages: const [
                  ('Providers', CrabforgeSymbols.vpnKey),
                  ('Client connections', CrabforgeSymbols.devices),
                ],
                primaryCount: 1,
                selectedIndex: index,
                onSelected: (index) => page.value = index,
              ),
            ),
          ),
        ),
      ),
    );
    final clients = find.text('Client connections');
    Focus.of(tester.element(find.text('Providers'))).requestFocus();
    await tester.pumpAndSettle();
    await tester.sendKeyEvent(LogicalKeyboardKey.tab);
    await tester.pumpAndSettle();
    expect(Focus.of(tester.element(clients)).hasFocus, isTrue);
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pumpAndSettle();
    expect(page.value, 1);
    expect(
      tester.getSemantics(clients).flagsCollection.isSelected,
      Tristate.isTrue,
    );
    expect(tester.binding.transientCallbackCount, 0);
    expect(tester.takeException(), isNull);
  }, variant: TargetPlatformVariant.only(TargetPlatform.linux));

  testWidgets('Compact brand retains its localized About action and image', (
    tester,
  ) async {
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          appBar: AppBar(
            title: SizedBox(
              width: 80,
              child: TextButton(
                onPressed: () {},
                child: const WorkspaceBrand(),
              ),
            ),
          ),
        ),
      ),
    );
    expect(find.text('Crabforge'), findsNothing);
    expect(find.byType(CrabforgeMark), findsOneWidget);
    expect(find.bySemanticsLabel('About Crabforge'), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('Long header actions wrap inside the content panel', (
    tester,
  ) async {
    await tester.pumpWidget(
      const MaterialApp(
        home: Scaffold(
          body: SizedBox(
            width: 620,
            child: WorkspaceHeader(
              title: 'Providers',
              actions: [
                SizedBox(width: 320, height: 40, child: Text('Sync')),
                SizedBox(width: 320, height: 40, child: Text('Add')),
              ],
            ),
          ),
        ),
      ),
    );
    expect(tester.takeException(), isNull);
    expect(
      tester.getTopLeft(find.text('Add')).dy,
      greaterThan(tester.getBottomLeft(find.text('Sync')).dy),
    );
  });

  test('Expressive controls and surfaces use the workspace shape scale', () {
    final theme = workspaceTheme(Brightness.light, WorkspaceFont.googleSans);
    for (final style in [
      theme.elevatedButtonTheme.style!,
      theme.filledButtonTheme.style!,
      theme.outlinedButtonTheme.style!,
    ]) {
      final rest = style.shape!.resolve({}) as RoundedRectangleBorder;
      final pressed =
          style.shape!.resolve({WidgetState.pressed}) as RoundedRectangleBorder;
      expect(rest.borderRadius, BorderRadius.circular(12));
      expect(pressed.borderRadius, BorderRadius.circular(8));
    }
    for (final style in [
      theme.iconButtonTheme.style!,
      theme.textButtonTheme.style!,
    ]) {
      expect(style.shape!.resolve({}), isA<StadiumBorder>());
      expect(
        style.shape!.resolve({WidgetState.pressed}),
        const RoundedRectangleBorder(borderRadius: MaterialShape.small),
      );
    }
    expect(
      theme.cardTheme.shape,
      const RoundedRectangleBorder(borderRadius: MaterialShape.medium),
    );
    expect(
      theme.listTileTheme.shape,
      const RoundedRectangleBorder(borderRadius: MaterialShape.large),
    );
    expect(
      theme.dialogTheme.shape,
      const RoundedRectangleBorder(borderRadius: MaterialShape.extraLarge),
    );
    expect(theme.navigationBarTheme.indicatorShape, MaterialShape.full);
    expect(
      theme.dropdownMenuTheme.menuStyle!.shape!.resolve({}),
      const RoundedRectangleBorder(borderRadius: MaterialShape.large),
    );
    final menuItemShape = theme.menuButtonTheme.style!.shape!;
    expect(
      menuItemShape.resolve({}),
      const RoundedRectangleBorder(borderRadius: MaterialShape.extraSmall),
    );
    expect(
      menuItemShape.resolve({WidgetState.selected}),
      theme.cardTheme.shape,
    );
    expect(
      theme.inputDecorationTheme.border,
      const OutlineInputBorder(borderRadius: MaterialShape.extraSmall),
    );
    expect(theme.appBarTheme.titleTextStyle!.fontWeight, FontWeight.w500);
    expect(theme.dialogTheme.titleTextStyle!.fontWeight, FontWeight.w500);
  });
}
