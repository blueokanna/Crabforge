import 'package:flutter/material.dart';
import 'package:flutter/scheduler.dart';

/// App-authored motion shares the engine's frame timestamps. The ticker only
/// requests frames while a visible transition has work to do.
class WorkspaceMotion extends StatefulWidget {
  const WorkspaceMotion({super.key, required this.child});

  final Widget child;

  static MotionClock of(BuildContext context) =>
      context.dependOnInheritedWidgetOfExactType<_MotionScope>()!.clock;

  static bool enabled(BuildContext context) =>
      TickerMode.valuesOf(context).enabled &&
      !MediaQuery.disableAnimationsOf(context);

  static const Duration pageDuration = Duration(milliseconds: 240);
  static const Curve spatial = Cubic(.2, 0, 0, 1);
  static const Curve effects = Cubic(.2, 0, .1, 1);

  @override
  State<WorkspaceMotion> createState() => _WorkspaceMotionState();
}

class _WorkspaceMotionState extends State<WorkspaceMotion>
    with SingleTickerProviderStateMixin {
  late final _clock = MotionClock(this);
  late final AppLifecycleListener _lifecycle;

  @override
  void initState() {
    super.initState();
    _lifecycle = AppLifecycleListener(onStateChange: _visibility);
    if (_lifecycle.binding.lifecycleState case final state?) _visibility(state);
  }

  void _visibility(AppLifecycleState state) => _clock._setVisible(
    state == AppLifecycleState.resumed || state == AppLifecycleState.inactive,
  );

  @override
  void dispose() {
    _lifecycle.dispose();
    _clock.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) =>
      _MotionScope(clock: _clock, child: widget.child);
}

class _MotionScope extends InheritedWidget {
  const _MotionScope({required this.clock, required super.child});

  final MotionClock clock;

  @override
  bool updateShouldNotify(_MotionScope oldWidget) => oldWidget.clock != clock;
}

class MotionClock extends ChangeNotifier {
  MotionClock(TickerProvider vsync) {
    _ticker = vsync.createTicker(_tick);
  }

  late final Ticker _ticker;
  Duration _time = Duration.zero;
  Duration _last = Duration.zero;
  bool _visible = true;
  bool _dispatching = false;

  Duration get time => _time;

  void _tick(Duration elapsed) {
    _time += elapsed - _last;
    _last = elapsed;
    _dispatching = true;
    try {
      notifyListeners();
    } finally {
      _dispatching = false;
      _sync();
    }
  }

  void _setVisible(bool value) {
    _visible = value;
    _sync();
  }

  void _sync() {
    if (_dispatching) return;
    if (_visible && hasListeners) {
      if (!_ticker.isActive) _ticker.start();
    } else if (_ticker.isActive) {
      _ticker.stop();
      _last = Duration.zero;
    }
  }

  @override
  void addListener(VoidCallback listener) {
    super.addListener(listener);
    _sync();
  }

  @override
  void removeListener(VoidCallback listener) {
    super.removeListener(listener);
    _sync();
  }

  @override
  void dispose() {
    _ticker.dispose();
    super.dispose();
  }
}
