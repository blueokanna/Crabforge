import 'dart:typed_data';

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

ThemeData workspaceTheme(
  Brightness brightness,
  WorkspaceFont font, {
  Color? accent,
  bool highContrast = false,
}) {
  final colors = ColorScheme.fromSeed(
    seedColor: accent ?? const Color(0xffb45032),
    brightness: brightness,
    dynamicSchemeVariant: DynamicSchemeVariant.expressive,
    contrastLevel: highContrast ? 1 : 0,
  );
  const cardShape = RoundedRectangleBorder(borderRadius: MaterialShape.medium);
  const menuShape = RoundedRectangleBorder(borderRadius: MaterialShape.large);
  const menuItemShape = RoundedRectangleBorder(
    borderRadius: MaterialShape.extraSmall,
  );
  const fieldBorder = OutlineInputBorder(
    borderRadius: MaterialShape.extraSmall,
  );
  final buttonShape = WidgetStateProperty.resolveWith<OutlinedBorder>(
    (states) => states.contains(WidgetState.pressed)
        ? const RoundedRectangleBorder(borderRadius: MaterialShape.small)
        : cardShape,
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
    splashFactory: InkRipple.splashFactory,
    actionIconTheme: ActionIconThemeData(
      backButtonIconBuilder: (_) => const Icon(CrabforgeSymbols.arrowBack),
      closeButtonIconBuilder: (_) => const Icon(CrabforgeSymbols.close),
      drawerButtonIconBuilder: (_) => const Icon(CrabforgeSymbols.menu),
      endDrawerButtonIconBuilder: (_) => const Icon(CrabforgeSymbols.menu),
    ),
    cardTheme: const CardThemeData(margin: EdgeInsets.zero, shape: cardShape),
    dividerTheme: DividerThemeData(
      color: highContrast ? colors.outline : colors.outlineVariant,
      thickness: 1,
    ),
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
      indicatorShape: MaterialShape.full,
    ),
    navigationBarTheme: NavigationBarThemeData(
      backgroundColor: colors.surfaceContainerLow,
      elevation: 0,
      indicatorShape: MaterialShape.full,
    ),
    searchBarTheme: SearchBarThemeData(
      elevation: const WidgetStatePropertyAll(0),
      backgroundColor: WidgetStatePropertyAll(colors.surfaceContainerHigh),
      constraints: const BoxConstraints(minHeight: 48),
      shape: const WidgetStatePropertyAll(MaterialShape.full),
    ),
    inputDecorationTheme: InputDecorationThemeData(
      filled: true,
      fillColor: colors.surfaceContainerLowest,
      border: fieldBorder,
      enabledBorder: fieldBorder.copyWith(
        borderSide: BorderSide(
          color: highContrast ? colors.outline : colors.outlineVariant,
        ),
      ),
      focusedBorder: fieldBorder.copyWith(
        borderSide: BorderSide(
          color: colors.primary,
          width: highContrast ? 3 : 2,
        ),
      ),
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
    animationDuration: MaterialMotion.fast,
    minimumSize: const WidgetStatePropertyAll(Size(64, 40)),
  );
  final emphasized = theme.textTheme.copyWith(
    titleMedium: theme.textTheme.titleMedium?.copyWith(
      fontWeight: FontWeight.w600,
    ),
    labelLarge: theme.textTheme.labelLarge?.copyWith(
      fontWeight: FontWeight.w600,
    ),
  );
  return theme.copyWith(
    textTheme: emphasized,
    elevatedButtonTheme: ElevatedButtonThemeData(style: button),
    filledButtonTheme: FilledButtonThemeData(style: button),
    outlinedButtonTheme: OutlinedButtonThemeData(style: button),
    textButtonTheme: TextButtonThemeData(
      style: ButtonStyle(
        shape: roundButtonShape,
        animationDuration: MaterialMotion.fast,
      ),
    ),
    iconButtonTheme: IconButtonThemeData(
      style: ButtonStyle(
        shape: roundButtonShape,
        animationDuration: MaterialMotion.fast,
      ),
    ),
    appBarTheme: theme.appBarTheme.copyWith(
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
