import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';

import 'material_symbols.dart';

enum WorkspaceFont {
  googleSans('google-sans', 'Google Sans'),
  harmonyOs('harmonyos-sans-sc', 'HarmonyOS Sans SC');

  const WorkspaceFont(this.preference, this.label);

  final String preference;
  final String label;

  static WorkspaceFont fromPreference(String preference) =>
      preference == harmonyOs.preference ? harmonyOs : googleSans;

  String get family => 'packages/crabforge_assets/$label';

  List<String> get fallback => switch (this) {
    googleSans => [harmonyOs.family, _korean],
    harmonyOs => [_korean],
  };

  static const _korean = 'packages/crabforge_assets/Noto Sans KR';
}

const systemAccentChannel = 'com.blue.crabforge/system-accent';
const workspaceWideBreakpoint = 820.0;

abstract final class MaterialSpacing {
  static const compact = 4.0;
  static const small = 8.0;
  static const medium = 12.0;
  static const large = 16.0;
  static const inset = 20.0;
  static const section = 24.0;
}

abstract final class MaterialMotion {
  static const fast = Duration(milliseconds: 150);
  static const standard = Duration(milliseconds: 250);
  static const spatial = Curves.easeInOutCubicEmphasized;

  static Duration duration(BuildContext context, [Duration value = standard]) =>
      MediaQuery.disableAnimationsOf(context) ? Duration.zero : value;
}

abstract final class MaterialShape {
  static const none = BorderRadius.zero;
  static const extraSmall = BorderRadius.all(Radius.circular(4));
  static const small = BorderRadius.all(Radius.circular(8));
  static const medium = BorderRadius.all(Radius.circular(12));
  static const large = BorderRadius.all(Radius.circular(16));
  static const largeIncreased = BorderRadius.all(Radius.circular(20));
  static const extraLarge = BorderRadius.all(Radius.circular(28));
  static const full = StadiumBorder();
}

Color? decodeSystemAccent(ByteData? bytes) {
  if (bytes == null || bytes.lengthInBytes != 4) return null;
  final argb = bytes.getUint32(0, Endian.little);
  return argb >> 24 == 0xff ? Color(argb) : null;
}

bool get desktopWorkspace => switch (defaultTargetPlatform) {
  TargetPlatform.linux ||
  TargetPlatform.macOS ||
  TargetPlatform.windows => true,
  _ => false,
};

ColorScheme _workspaceColors(
  Brightness brightness,
  Color? accent,
  bool highContrast,
) {
  final contrast = highContrast ? 1.0 : 0.0;
  if (accent != null || !desktopWorkspace) {
    return ColorScheme.fromSeed(
      seedColor: accent ?? const Color(0xffb45032),
      brightness: brightness,
      dynamicSchemeVariant: DynamicSchemeVariant.expressive,
      contrastLevel: contrast,
    );
  }
  // Keep the heat of the copper shell in actions, with steel neutrals behind it.
  final copper = ColorScheme.fromSeed(
    seedColor: const Color(0xffbd4015),
    brightness: brightness,
    dynamicSchemeVariant: DynamicSchemeVariant.vibrant,
    contrastLevel: contrast,
  );
  return ColorScheme.fromSeed(
    seedColor: const Color(0xff38466c),
    brightness: brightness,
    dynamicSchemeVariant: DynamicSchemeVariant.expressive,
    contrastLevel: contrast,
    primary: copper.primary,
    onPrimary: copper.onPrimary,
    primaryContainer: copper.primaryContainer,
    onPrimaryContainer: copper.onPrimaryContainer,
    primaryFixed: copper.primaryFixed,
    primaryFixedDim: copper.primaryFixedDim,
    onPrimaryFixed: copper.onPrimaryFixed,
    onPrimaryFixedVariant: copper.onPrimaryFixedVariant,
    inversePrimary: copper.inversePrimary,
    surfaceTint: copper.surfaceTint,
  );
}

ThemeData workspaceTheme(
  Brightness brightness,
  WorkspaceFont font, {
  Color? accent,
  bool highContrast = false,
  bool reduceMotion = false,
}) {
  final colors = _workspaceColors(brightness, accent, highContrast);
  final desktop = desktopWorkspace;
  final line = highContrast ? colors.outline : colors.outlineVariant;
  final focus = BorderSide(color: colors.primary, width: highContrast ? 3 : 2);
  final focusSide = desktop
      ? WidgetStateProperty.resolveWith<BorderSide?>((states) {
          if (states.contains(WidgetState.disabled)) return null;
          return states.contains(WidgetState.focused)
              ? focus.copyWith(strokeAlign: BorderSide.strokeAlignOutside)
              : null;
        })
      : null;
  final motion = reduceMotion ? Duration.zero : MaterialMotion.fast;
  const cardShape = RoundedRectangleBorder(borderRadius: MaterialShape.medium);
  const menuShape = RoundedRectangleBorder(borderRadius: MaterialShape.large);
  const menuItemShape = RoundedRectangleBorder(
    borderRadius: MaterialShape.extraSmall,
  );
  final fieldBorder = OutlineInputBorder(
    borderRadius: desktop ? MaterialShape.medium : MaterialShape.extraSmall,
  );
  final buttonShape = WidgetStateProperty.resolveWith<OutlinedBorder>(
    (states) =>
        states.contains(WidgetState.pressed) ? cardShape : MaterialShape.full,
  );
  final roundButtonShape = WidgetStateProperty.resolveWith<OutlinedBorder>(
    (states) => states.contains(WidgetState.pressed)
        ? const RoundedRectangleBorder(borderRadius: MaterialShape.small)
        : states.contains(WidgetState.selected)
        ? cardShape
        : MaterialShape.full,
  );
  final theme = ThemeData(
    useMaterial3: true,
    colorScheme: colors,
    scaffoldBackgroundColor: colors.surfaceContainerLow,
    typography: Typography.material2021(colorScheme: colors),
    fontFamily: font.family,
    fontFamilyFallback: font.fallback,
    splashFactory: reduceMotion
        ? NoSplash.splashFactory
        : InkRipple.splashFactory,
    hoverColor: desktop ? colors.onSurface.withValues(alpha: .07) : null,
    focusColor: desktop
        ? colors.primary.withValues(alpha: highContrast ? .24 : .14)
        : null,
    actionIconTheme: ActionIconThemeData(
      backButtonIconBuilder: (_) => const Icon(CrabforgeSymbols.arrowBack),
      closeButtonIconBuilder: (_) => const Icon(CrabforgeSymbols.close),
      drawerButtonIconBuilder: (_) => const Icon(CrabforgeSymbols.menu),
      endDrawerButtonIconBuilder: (_) => const Icon(CrabforgeSymbols.menu),
    ),
    cardTheme: CardThemeData(
      margin: EdgeInsets.zero,
      shape: desktop && highContrast
          ? cardShape.copyWith(side: BorderSide(color: line))
          : cardShape,
      color: desktop ? colors.surfaceContainer : null,
      elevation: desktop ? 0 : null,
    ),
    dividerTheme: DividerThemeData(color: line, thickness: 1),
    scrollbarTheme: desktop
        ? ScrollbarThemeData(
            thickness: WidgetStateProperty.resolveWith(
              (states) =>
                  states.contains(WidgetState.hovered) ||
                      states.contains(WidgetState.dragged)
                  ? 10
                  : 6,
            ),
            thumbColor: WidgetStateProperty.resolveWith((states) {
              if (states.contains(WidgetState.dragged)) return colors.primary;
              if (states.contains(WidgetState.hovered) || highContrast) {
                return colors.outline;
              }
              return colors.outline.withValues(alpha: .60);
            }),
          )
        : null,
    bottomSheetTheme: BottomSheetThemeData(
      backgroundColor: colors.surfaceContainerLow,
      modalBackgroundColor: colors.surfaceContainerLow,
      shape: const RoundedRectangleBorder(
        borderRadius: BorderRadius.vertical(top: Radius.circular(28)),
      ),
    ),
    listTileTheme: const ListTileThemeData(
      shape: RoundedRectangleBorder(borderRadius: MaterialShape.large),
    ),
    drawerTheme: const DrawerThemeData(
      shape: RoundedRectangleBorder(borderRadius: MaterialShape.none),
    ),
    navigationDrawerTheme: NavigationDrawerThemeData(
      backgroundColor: colors.surfaceContainerLow,
      elevation: 0,
      tileHeight: 52,
      indicatorSize: const Size(double.infinity, 48),
      indicatorShape: desktop ? cardShape : MaterialShape.full,
      indicatorColor: desktop ? colors.primaryContainer : null,
    ),
    navigationBarTheme: NavigationBarThemeData(
      backgroundColor: colors.surfaceContainerLow,
      elevation: 0,
      indicatorColor: desktop ? colors.primaryContainer : null,
      indicatorShape: MaterialShape.full,
    ),
    searchBarTheme: SearchBarThemeData(
      elevation: const WidgetStatePropertyAll(0),
      backgroundColor: WidgetStatePropertyAll(
        desktop ? colors.surfaceContainerLow : colors.surfaceContainerHigh,
      ),
      constraints: const BoxConstraints(minHeight: 48),
      shape: WidgetStatePropertyAll(desktop ? cardShape : MaterialShape.full),
      side: desktop
          ? WidgetStateProperty.resolveWith(
              (states) =>
                  focusSide!.resolve(states) ??
                  BorderSide(
                    color: states.contains(WidgetState.hovered)
                        ? colors.outline
                        : line,
                  ),
            )
          : null,
    ),
    inputDecorationTheme: InputDecorationThemeData(
      filled: true,
      fillColor: colors.surfaceContainerLowest,
      border: fieldBorder,
      enabledBorder: fieldBorder.copyWith(borderSide: BorderSide(color: line)),
      focusedBorder: fieldBorder.copyWith(borderSide: focus),
    ),
    dropdownMenuTheme: const DropdownMenuThemeData(
      menuStyle: MenuStyle(shape: WidgetStatePropertyAll(menuShape)),
    ),
    menuTheme: const MenuThemeData(
      style: MenuStyle(shape: WidgetStatePropertyAll(menuShape)),
    ),
    menuButtonTheme: MenuButtonThemeData(
      style: ButtonStyle(
        shape: WidgetStateProperty.resolveWith(
          (states) =>
              states.contains(WidgetState.selected) ? cardShape : menuItemShape,
        ),
      ),
    ),
    popupMenuTheme: const PopupMenuThemeData(shape: menuShape),
    chipTheme: const ChipThemeData(
      shape: RoundedRectangleBorder(borderRadius: MaterialShape.small),
    ),
    snackBarTheme: SnackBarThemeData(
      shape: cardShape,
      elevation: 3,
      backgroundColor: colors.inverseSurface,
      actionTextColor: colors.inversePrimary,
    ),
    progressIndicatorTheme: const ProgressIndicatorThemeData(
      // Flutter still requires an explicit opt-in for the updated indicators.
      // ignore: deprecated_member_use
      year2023: false,
    ),
    tooltipTheme: const TooltipThemeData(
      waitDuration: Duration(milliseconds: 400),
      preferBelow: false,
    ),
  );
  final button = ButtonStyle(
    shape: buttonShape,
    side: focusSide,
    animationDuration: motion,
    minimumSize: const WidgetStatePropertyAll(Size(64, 40)),
  );
  final roundButton = ButtonStyle(
    shape: roundButtonShape,
    side: focusSide,
    animationDuration: motion,
  );
  final emphasized = theme.textTheme.copyWith(
    titleMedium: theme.textTheme.titleMedium?.copyWith(
      fontWeight: FontWeight.w600,
    ),
    labelLarge: theme.textTheme.labelLarge?.copyWith(
      fontWeight: FontWeight.w600,
    ),
  );
  final navigationIcons = WidgetStateProperty.resolveWith<IconThemeData>(
    (states) => IconThemeData(
      size: 22,
      color: states.contains(WidgetState.selected)
          ? colors.onPrimaryContainer
          : colors.onSurfaceVariant,
    ),
  );
  WidgetStateProperty<TextStyle> labels(
    TextStyle style, {
    required bool drawer,
  }) => WidgetStateProperty.resolveWith((states) {
    final selected = states.contains(WidgetState.selected);
    return style.copyWith(
      color: selected
          ? (drawer ? colors.onPrimaryContainer : colors.primary)
          : colors.onSurfaceVariant,
      fontWeight: selected ? FontWeight.w700 : FontWeight.w500,
    );
  });
  return theme.copyWith(
    textTheme: emphasized,
    navigationDrawerTheme: desktop
        ? theme.navigationDrawerTheme.copyWith(
            iconTheme: navigationIcons,
            labelTextStyle: labels(emphasized.labelLarge!, drawer: true),
          )
        : null,
    navigationBarTheme: desktop
        ? theme.navigationBarTheme.copyWith(
            iconTheme: navigationIcons,
            labelTextStyle: labels(emphasized.labelMedium!, drawer: false),
          )
        : null,
    elevatedButtonTheme: ElevatedButtonThemeData(style: button),
    filledButtonTheme: FilledButtonThemeData(
      style: desktop
          ? button.copyWith(
              side: WidgetStateProperty.resolveWith(
                (states) => focusSide!
                    .resolve(states)
                    ?.copyWith(color: colors.onSurface),
              ),
            )
          : button,
    ),
    outlinedButtonTheme: OutlinedButtonThemeData(style: button),
    textButtonTheme: TextButtonThemeData(style: roundButton),
    iconButtonTheme: IconButtonThemeData(style: roundButton),
    appBarTheme: theme.appBarTheme.copyWith(
      centerTitle: desktop ? false : null,
      foregroundColor: desktop ? colors.onSurfaceVariant : null,
      backgroundColor: colors.surfaceContainerLow,
      scrolledUnderElevation: 0,
      titleTextStyle: theme.textTheme.titleLarge?.copyWith(
        fontWeight: FontWeight.w500,
      ),
    ),
    dialogTheme: theme.dialogTheme.copyWith(
      backgroundColor: colors.surfaceContainerHigh,
      elevation: 6,
      shape: const RoundedRectangleBorder(
        borderRadius: MaterialShape.extraLarge,
      ),
      titleTextStyle: theme.textTheme.headlineSmall?.copyWith(
        fontWeight: FontWeight.w500,
      ),
    ),
  );
}
