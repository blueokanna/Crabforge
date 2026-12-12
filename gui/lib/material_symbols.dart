import 'package:flutter/widgets.dart';

class ExpansionArrow extends StatelessWidget {
  const ExpansionArrow({super.key});

  @override
  Widget build(BuildContext context) {
    final controller = ExpansibleController.of(context);
    return ListenableBuilder(
      listenable: controller,
      builder: (_, child) => AnimatedRotation(
        turns: controller.isExpanded ? 0.5 : 0,
        duration: MediaQuery.disableAnimationsOf(context)
            ? Duration.zero
            : const Duration(milliseconds: 180),
        child: child,
      ),
      child: const Icon(CrabforgeSymbols.arrowDropDown),
    );
  }
}

/// Google Material Symbols Rounded, upstream revision 10ecc14790612ca8fd164e3f4ffe9c16fc50d5b7.
/// Regenerate the subset described in assets/fonts/manifest.json when adding code points.
abstract final class CrabforgeSymbols {
  static const _family = 'Material Symbols Rounded';
  static const _package = 'crabforge_assets';

  static const arrowBack = IconData(
    0xe5c4,
    fontFamily: _family,
    fontPackage: _package,
    matchTextDirection: true,
  );
  static const arrowDropDown = IconData(
    0xe5c5,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const arrowDropUp = IconData(
    0xe5c7,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const close = IconData(
    0xe5cd,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const code = IconData(
    0xe86f,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const menu = IconData(
    0xe5d2,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const accountTree = IconData(
    0xe97a,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const add = IconData(
    0xe145,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const addCircle = IconData(
    0xe990,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const addLink = IconData(
    0xe178,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const altRoute = IconData(
    0xf184,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const arrowDownward = IconData(
    0xe5db,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const arrowUpward = IconData(
    0xe5d8,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const article = IconData(
    0xef42,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const assignmentInd = IconData(
    0xe85e,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const bolt = IconData(
    0xea0b,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const bookmarkAdd = IconData(
    0xe598,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const bookmarks = IconData(
    0xe98b,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const check = IconData(
    0xe668,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const checkCircle = IconData(
    0xf0be,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const chevronLeft = IconData(
    0xe5cb,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const chevronRight = IconData(
    0xe5cc,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const circle = IconData(
    0xef4a,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const contentCopy = IconData(
    0xe14d,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const createNewFolder = IconData(
    0xe2cc,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const delete = IconData(
    0xe92e,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const description = IconData(
    0xe873,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const devices = IconData(
    0xe326,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const dns = IconData(
    0xe875,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const download = IconData(
    0xf090,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const edit = IconData(
    0xf097,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const editSquare = IconData(
    0xf88d,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const error = IconData(
    0xf8b6,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const extension = IconData(
    0xe87b,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const fileDownload = IconData(
    0xf090,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const folder = IconData(
    0xe2c7,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const folderCopy = IconData(
    0xebbd,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const folderOpen = IconData(
    0xe2c8,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const formatSize = IconData(
    0xe245,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const gridView = IconData(
    0xe9b0,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const groupAdd = IconData(
    0xe7f0,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const groupWork = IconData(
    0xe886,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const history = IconData(
    0xe8b3,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const hub = IconData(
    0xe9f4,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const info = IconData(
    0xe88e,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const insertDriveFile = IconData(
    0xe66d,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const inventory2 = IconData(
    0xe1a1,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const iosShare = IconData(
    0xe6b8,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const key = IconData(
    0xe73c,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const language = IconData(
    0xea07,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const link = IconData(
    0xe250,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const linkOff = IconData(
    0xe16f,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const lock = IconData(
    0xe899,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const login = IconData(
    0xea77,
    fontFamily: _family,
    fontPackage: _package,
    matchTextDirection: true,
  );
  static const logout = IconData(
    0xe9ba,
    fontFamily: _family,
    fontPackage: _package,
    matchTextDirection: true,
  );
  static const manageAccounts = IconData(
    0xf02e,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const memory = IconData(
    0xe322,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const person = IconData(
    0xf0d3,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const playArrow = IconData(
    0xe037,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const playlistAdd = IconData(
    0xe03b,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const psychology = IconData(
    0xea4a,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const pushPin = IconData(
    0xf10d,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const radioButtonChecked = IconData(
    0xe837,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const radioButtonUnchecked = IconData(
    0xe836,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const refresh = IconData(
    0xe5d5,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const removeCircle = IconData(
    0xf08f,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const restore = IconData(
    0xe8b3,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const rule = IconData(
    0xf1c2,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const search = IconData(
    0xef7a,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const searchOff = IconData(
    0xea76,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const settings = IconData(
    0xe8b8,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const settingsBackupRestore = IconData(
    0xe8ba,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const settingsEthernet = IconData(
    0xe8be,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const share = IconData(
    0xe80d,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const shortcut = IconData(
    0xf57a,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const stop = IconData(
    0xe047,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const storefront = IconData(
    0xea12,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const sync = IconData(
    0xe627,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const terminal = IconData(
    0xeb8e,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const timeline = IconData(
    0xe922,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const toggleOff = IconData(
    0xe9f5,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const toggleOn = IconData(
    0xe9f6,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const tune = IconData(
    0xe429,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const update = IconData(
    0xe923,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const viewList = IconData(
    0xe8ef,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const visibility = IconData(
    0xe8f4,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const visibilityOff = IconData(
    0xe8f5,
    fontFamily: _family,
    fontPackage: _package,
  );
  static const vpnKey = IconData(
    0xe0da,
    fontFamily: _family,
    fontPackage: _package,
  );
}
