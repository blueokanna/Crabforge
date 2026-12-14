import 'package:flutter/material.dart';

import 'appearance.dart';
import 'material_symbols.dart';
import 'workspace_motion.dart';

PopupMenuItem<T> workspaceMenuChoice<T>({
  required T value,
  required bool selected,
  required Widget label,
}) => PopupMenuItem<T>(
  value: value,
  child: Semantics(
    selected: selected,
    child: Row(
      children: [
        SizedBox.square(
          dimension: 24,
          child: selected ? const Icon(CrabforgeSymbols.check, size: 20) : null,
        ),
        const SizedBox(width: 12),
        Flexible(child: label),
      ],
    ),
  ),
);

class CrabforgeMark extends StatelessWidget {
  const CrabforgeMark({super.key, required this.size});

  final double size;

  @override
  Widget build(BuildContext context) => Image.asset(
    'crabforge-mark.png',
    package: 'crabforge_assets',
    width: size,
    height: size,
    cacheWidth: (size * MediaQuery.devicePixelRatioOf(context)).ceil().clamp(
      32,
      512,
    ),
    excludeFromSemantics: true,
  );
}

class WorkspaceBrand extends StatelessWidget {
  const WorkspaceBrand({super.key});

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final about = MaterialLocalizations.of(context)
        .aboutListTileTitle('Crabforge');
    return Tooltip(
      message: about,
      excludeFromSemantics: true,
      child: Semantics(
        label: about,
        excludeSemantics: true,
        child: LayoutBuilder(
          builder: (context, bounds) {
            const mark = CrabforgeMark(size: 40);
            final title = theme.textTheme.titleLarge!;
            final size = MediaQuery.textScalerOf(context).scale(title.fontSize!);
            if (bounds.maxWidth < 50 + size * 5 || size > 34) return mark;
            return Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                mark,
                const SizedBox(width: 10),
                Flexible(
                  child: Text(
                    'Crabforge',
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: title.copyWith(
                      fontWeight: FontWeight.w700,
                      letterSpacing: -.6,
                    ),
                  ),
                ),
              ],
            );
          },
        ),
      ),
    );
  }
}

RoundedRectangleBorder workspacePanelShape(BuildContext context) {
  final theme = Theme.of(context);
  final contrast = MediaQuery.highContrastOf(context);
  return RoundedRectangleBorder(
    borderRadius: MaterialShape.largeIncreased,
    side: BorderSide(
      color: contrast
          ? theme.colorScheme.outline
          : theme.colorScheme.outlineVariant.withValues(alpha: .55),
      width: contrast ? 2 : 1,
    ),
  );
}

class WorkspaceSidebar extends StatelessWidget {
  const WorkspaceSidebar({
    super.key,
    required this.pages,
    required this.primaryCount,
    required this.selectedIndex,
    required this.onSelected,
  });

  final List<(String, IconData)> pages;
  final int primaryCount;
  final int selectedIndex;
  final ValueChanged<int> onSelected;

  @override
  Widget build(BuildContext context) {
    final theme = NavigationDrawerTheme.of(context);
    final textSize = MediaQuery.textScalerOf(context).scale(14);
    final width = (224 + (textSize - 14) * 4).clamp(224.0, 280.0);
    final height = (textSize * 3 + 6).clamp(48.0, double.infinity);
    return SizedBox(
      width: width,
      child: NavigationDrawerTheme(
        data: theme.copyWith(
          tileHeight: height + 4,
          indicatorSize: Size(double.infinity, height),
        ),
        child: NavigationDrawer(
          selectedIndex: selectedIndex,
          onDestinationSelected: onSelected,
          children: [
            const SizedBox(height: 12),
            for (final (index, (label, icon)) in pages.indexed) ...[
              if (index == primaryCount)
                const Divider(height: 32, indent: 28, endIndent: 28),
              NavigationDrawerDestination(
                icon: Icon(icon),
                selectedIcon: Icon(icon, fill: 1),
                label: SizedBox(
                  width: width - 88,
                  child: Tooltip(
                    message: label,
                    excludeFromSemantics: true,
                    child: Text(
                      label,
                      maxLines: 2,
                      overflow: TextOverflow.ellipsis,
                    ),
                  ),
                ),
              ),
            ],
          ],
        ),
      ),
    );
  }
}

class WorkspaceHeader extends StatelessWidget {
  const WorkspaceHeader({
    super.key,
    required this.title,
    this.detail,
    this.actions = const [],
  });

  final String title;
  final String? detail;
  final List<Widget> actions;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Padding(
      padding: const EdgeInsets.only(bottom: 24),
      child: LayoutBuilder(
        builder: (context, bounds) {
          final typography = theme.textTheme;
          final heading = Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Semantics(
                header: true,
                child: Text(
                  title,
                  style:
                      (bounds.maxWidth >= 600
                              ? typography.headlineLarge
                              : typography.headlineMedium)
                          ?.copyWith(
                            fontWeight: FontWeight.w700,
                            letterSpacing: -.5,
                          ),
                ),
              ),
              if (detail case final String detail)
                Padding(
                  padding: const EdgeInsets.only(top: 6),
                  child: Text(
                    detail,
                    style: typography.bodyMedium?.copyWith(
                      color: theme.colorScheme.onSurfaceVariant,
                    ),
                  ),
                ),
            ],
          );
          if (actions.isEmpty) return heading;
          final controls = Wrap(
            spacing: 8,
            runSpacing: 8,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: actions,
          );
          if (actions.length > 1 &&
              (bounds.maxWidth < 600 ||
                  MediaQuery.textScalerOf(context).scale(16) >= 22)) {
            return Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [heading, const SizedBox(height: 12), controls],
            );
          }
          return Row(
            children: [
              Expanded(child: heading),
              const SizedBox(width: 24),
              ConstrainedBox(
                constraints: BoxConstraints(maxWidth: bounds.maxWidth * .62),
                child: controls,
              ),
            ],
          );
        },
      ),
    );
  }
}

class WorkspacePageTransition extends StatefulWidget {
  const WorkspacePageTransition({
    super.key,
    required this.page,
    required this.child,
  });

  final int page;
  final Widget child;

  @override
  State<WorkspacePageTransition> createState() =>
      _WorkspacePageTransitionState();
}

class _WorkspacePageTransitionState extends State<WorkspacePageTransition> {
  final _progress = ValueNotifier(1.0);
  MotionClock? _clock;
  Duration? _start;
  bool _enabled = false;
  double _offset = 12;
  double _opacity = .88;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final clock = WorkspaceMotion.of(context);
    _enabled = WorkspaceMotion.enabled(context);
    if (!_enabled || clock != _clock) _finish();
    _clock = clock;
  }

  @override
  void didUpdateWidget(WorkspacePageTransition oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (!_enabled || oldWidget.page == widget.page) return;
    final clock = _clock!;
    if (_start == null) {
      clock.addListener(_tick);
      _offset = widget.page > oldWidget.page ? 12 : -12;
      _opacity = .88;
    } else {
      _offset = _translation(_progress.value);
      _opacity = _fade(_progress.value);
    }
    _start = clock.time;
    _progress.value = 0;
  }

  double _translation(double progress) =>
      _offset * (1 - WorkspaceMotion.spatial.transform(progress));

  double _fade(double progress) =>
      _opacity + (1 - _opacity) * WorkspaceMotion.effects.transform(progress);

  void _tick() {
    final elapsed = _clock!.time - _start!;
    final value =
        elapsed.inMicroseconds / WorkspaceMotion.pageDuration.inMicroseconds;
    if (value >= 1) {
      _finish();
    } else {
      _progress.value = value;
    }
  }

  void _finish() {
    if (_start != null) _clock?.removeListener(_tick);
    _start = null;
    _progress.value = 1;
  }

  @override
  void dispose() {
    if (_start != null) _clock?.removeListener(_tick);
    _progress.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => ClipRect(
    child: ValueListenableBuilder<double>(
      valueListenable: _progress,
      child: RepaintBoundary(key: ValueKey(widget.page), child: widget.child),
      builder: (context, progress, child) => Opacity(
        opacity: _fade(progress),
        child: Transform.translate(
          offset: Offset(0, _translation(progress)),
          child: child,
        ),
      ),
    ),
  );
}

class WorkspaceStatus extends StatelessWidget {
  const WorkspaceStatus({
    super.key,
    required this.running,
    required this.expanded,
    required this.label,
    required this.tooltip,
    required this.compact,
    required this.onPressed,
  });

  final bool running;
  final bool expanded;
  final String label;
  final String tooltip;
  final bool compact;
  final VoidCallback onPressed;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    final background = running
        ? colors.tertiaryContainer
        : colors.surfaceContainerHigh;
    final foreground = running
        ? colors.onTertiaryContainer
        : colors.onSurfaceVariant;
    final icon = Icon(CrabforgeSymbols.dns, fill: running ? 1 : 0, size: 20);
    final style = TextButton.styleFrom(
      backgroundColor: background,
      foregroundColor: foreground,
    );
    return Semantics(
      expanded: expanded,
      child: compact
          ? IconButton.filledTonal(
              tooltip: '$tooltip · $label',
              style: style,
              onPressed: onPressed,
              icon: icon,
            )
          : Tooltip(
              message: tooltip,
              child: TextButton.icon(
                onPressed: onPressed,
                style: style,
                icon: icon,
                label: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Text(label),
                    const SizedBox(width: 4),
                    AnimatedRotation(
                      turns: expanded ? .5 : 0,
                      duration: MaterialMotion.duration(
                        context,
                        MaterialMotion.fast,
                      ),
                      child: const Icon(
                        CrabforgeSymbols.arrowDropDown,
                        size: 20,
                      ),
                    ),
                  ],
                ),
              ),
            ),
    );
  }
}
