part of 'route_activity.dart';

typedef _RouteLane = ({
  int id,
  int request,
  bool pending,
  bool answered,
  Color color,
});

class _RouteFlight {
  _RouteFlight(this.start);
  _RouteFlight.atProvider(Duration now) : start = now - travel;

  static const travel = Duration(milliseconds: 860);
  static const reply = Duration(milliseconds: 760);
  static const settle = Duration(milliseconds: 320);

  final Duration start;
  Duration? returning, arrival;

  Duration get reachesProvider => start + travel;

  void resolve(Duration now, {required bool answered}) {
    if (arrival != null) return;
    final ready = now > reachesProvider ? now : reachesProvider;
    if (answered) {
      returning = ready + const Duration(milliseconds: 100);
      arrival = returning! + reply;
    } else {
      arrival = ready;
    }
  }

  bool moving(Duration time) =>
      time < (arrival == null ? reachesProvider : arrival! + settle);

  bool inboundAt(Duration time) => returning != null && time >= returning!;

  double progress(Duration time, bool inbound) {
    final elapsed = time - (inbound ? returning! : start);
    return (elapsed.inMicroseconds / (inbound ? reply : travel).inMicroseconds)
        .clamp(0, 1);
  }
}

class _RoutePlayback extends ChangeNotifier {
  final _flights = <int, _RouteFlight>{};
  Set<int> _lastArrivals = const {};
  Set<int> _lastPending = const {};
  MotionClock? _clock;
  bool _listening = false;
  bool enabled = false;

  Duration _previousTick = Duration.zero;
  Duration _recovery = Duration.zero;
  Duration time = Duration.zero;
  _RouteFlight? operator [](int id) => _flights[id];

  ({double lift, double tilt}) get hubMotion {
    var outbound = 0.0;
    var inbound = 0.0;
    for (final flight in _flights.values) {
      final returning = flight.inboundAt(time);
      final progress = flight.progress(time, returning);
      // Ease in and out around the crossing. Concurrent requests share one lift.
      final phase = (progress - .5) / .22;
      if (phase.abs() >= 1) continue;
      final weight = 1 - phase * phase;
      if (returning) {
        inbound = math.max(inbound, weight * weight);
      } else {
        outbound = math.max(outbound, weight * weight);
      }
    }
    return (lift: math.max(outbound, inbound), tilt: outbound - inbound);
  }

  void bind(MotionClock clock, bool enabled) {
    if (_clock == clock && this.enabled == enabled) return;
    _listen(false);
    _flights.clear();
    _lastPending = const {};
    _clock = clock;
    this.enabled = enabled;
  }

  void update(List<_RouteLane> lanes, Set<int> arrivals, Set<int> pendingIds) {
    // Keep only the latest unfiltered snapshot. Hidden paths need no ticker.
    final previous = _lastArrivals;
    _lastArrivals = arrivals;
    if (!enabled) return;
    final wasPending = _lastPending;
    _lastPending = pendingIds;
    _flights.removeWhere((id, _) => !lanes.any((lane) => lane.id == id));
    final now = time;
    // Polls can deliver a whole fallback chain at once, newest attempt first.
    // Show attempts in dispatch order within a request. Separate requests travel concurrently.
    final ordered = lanes.toList()..sort((a, b) => a.id.compareTo(b.id));
    final nextStart = <int, Duration>{};
    for (final lane in ordered) {
      final arrived = arrivals.contains(lane.id) && !previous.contains(lane.id);
      if (!_flights.containsKey(lane.id) && (lane.pending || arrived)) {
        _flights[lane.id] = wasPending.contains(lane.id)
            ? _RouteFlight.atProvider(now)
            : _RouteFlight(nextStart[lane.request] ?? now);
      }
      final flight = _flights[lane.id];
      if (flight == null) continue;
      if (!lane.pending) flight.resolve(now, answered: lane.answered);
      final following = flight.start + const Duration(milliseconds: 140);
      if (following > now) nextStart[lane.request] = following;
    }
    _listen(_flights.values.any((flight) => flight.moving(now)));
  }

  void _listen(bool listen) {
    if (_listening == listen) return;
    _listening = listen;
    if (listen) {
      _previousTick = _clock!.time;
      _recovery = const Duration(milliseconds: 350);
      _clock!.addListener(_tick);
    } else {
      _clock!.removeListener(_tick);
    }
  }

  void _tick() {
    final now = _clock!.time;
    final delta = now - _previousTick;
    _previousTick = now;
    // Preserve the beginning of the flight on slow first paints. Bound the
    // total delay so a stalled renderer cannot queue a replay of old traffic.
    const step = Duration(milliseconds: 50);
    final excess = delta > step ? delta - step : Duration.zero;
    final skipped = excess < _recovery ? excess : _recovery;
    _recovery -= skipped;
    time += delta - skipped;
    notifyListeners();
    _listen(_flights.values.any((flight) => flight.moving(time)));
  }

  @override
  void dispose() {
    _listen(false);
    super.dispose();
  }
}

class _RouteMarkMotion extends FlowDelegate {
  _RouteMarkMotion(this.playback) : super(repaint: playback);

  final _RoutePlayback playback;

  @override
  void paintChildren(FlowPaintingContext context) {
    final motion = playback.hubMotion;
    if (motion.lift == 0) {
      context.paintChild(0);
      return;
    }
    final center = context.size.center(Offset.zero);
    context.paintChild(
      0,
      transform: Matrix4.identity()
        ..translateByDouble(center.dx, center.dy - 4 * motion.lift, 0, 1)
        ..rotateZ(.08 * motion.tilt)
        ..translateByDouble(-center.dx, -center.dy, 0, 1),
    );
  }

  @override
  bool shouldRepaint(_RouteMarkMotion oldDelegate) =>
      playback != oldDelegate.playback;
}

// Store each branch from its card towards the hub. Both travel directions
// share the dashed path's arc length, even on steep curves.
class _RouteBranch {
  _RouteBranch(this.port, Offset hub) {
    final path = Path()..moveTo(port.dx, port.dy);
    final mid = (port.dx + hub.dx) / 2;
    path.cubicTo(mid, port.dy, mid, hub.dy, hub.dx, hub.dy);
    metric = path.computeMetrics().single;
    final count = math.max(1, (metric.length / 11).round());
    final stride = metric.length / count;
    for (var i = 0; i < count; i++) {
      dashes.addPath(
        metric.extractPath(i * stride, (i + .52) * stride),
        Offset.zero,
      );
    }
  }

  final Offset port;
  final dashes = Path();
  late final PathMetric metric;
}

class _RouteGeometry {
  _RouteGeometry(this.size, this.horizontal, this.heights, this.slots) {
    final center = size.center(Offset.zero);
    if (!horizontal) {
      const hub = Offset(0, radius);
      final edge = Offset(0, size.height / 2 - inset);
      clients.add(_RouteBranch(center - edge, center - hub));
      providers.add(_RouteBranch(center + edge, center + hub));
      return;
    }
    const hub = Offset(radius, 0);
    final count = slots.reduce(math.max) + 1;
    for (var i = 0; i < count; i++) {
      final port = Offset(inset, (i + .5) * size.height / count);
      clients.add(_RouteBranch(port, center - hub));
    }
    var top = 0.0;
    for (final height in heights) {
      final port = Offset(size.width - inset, top + height / 2);
      providers.add(_RouteBranch(port, center + hub));
      top += height;
    }
  }

  static const radius = 32.0;
  static const inset = 22.0;
  final Size size;
  final bool horizontal;
  final List<double> heights;
  final List<int> slots;
  final clients = <_RouteBranch>[];
  final providers = <_RouteBranch>[];

  bool matches(
    Size size,
    bool horizontal,
    List<double> heights,
    List<int> slots,
  ) =>
      this.size == size &&
      this.horizontal == horizontal &&
      listEquals(this.heights, heights) &&
      listEquals(this.slots, slots);
}

class _RouteRail extends CustomPainter {
  _RouteRail(this.geometry, this.lanes, this.colors);

  final _RouteGeometry geometry;
  final List<_RouteLane> lanes;
  final ColorScheme colors;

  @override
  void paint(Canvas canvas, Size size) {
    final ink = Paint()..strokeCap = StrokeCap.round;
    void draw(_RouteBranch branch, _RouteLane lane) {
      final active = lane.pending || lane.answered;
      ink
        ..style = PaintingStyle.stroke
        ..strokeWidth = active ? 2 : 1.5
        ..color = Color.alphaBlend(
          lane.color.withValues(alpha: active ? .76 : .42),
          colors.outlineVariant,
        );
      canvas.drawPath(branch.dashes, ink);
      ink
        ..style = PaintingStyle.fill
        ..color = colors.surface;
      canvas.drawCircle(branch.port, 5, ink);
      canvas.drawCircle(branch.port, 3.5, ink..color = lane.color);
    }

    for (var i = 0; i < geometry.clients.length; i++) {
      final first = lanes[geometry.slots.indexOf(i)];
      final answer = lanes
          .where((lane) => lane.request == first.request && lane.answered)
          .firstOrNull;
      draw(geometry.clients[i], answer ?? first);
    }
    for (var i = 0; i < lanes.length; i++) {
      draw(geometry.providers[i], lanes[i]);
    }
  }

  @override
  bool shouldRepaint(_RouteRail oldDelegate) =>
      geometry != oldDelegate.geometry ||
      colors != oldDelegate.colors ||
      !listEquals(lanes, oldDelegate.lanes);
}

class _RouteFlights extends CustomPainter {
  _RouteFlights(this.geometry, this.lanes, this.colors, this.playback)
    : super(repaint: playback);

  final _RouteGeometry geometry;
  final List<_RouteLane> lanes;
  final ColorScheme colors;
  final _RoutePlayback playback;
  final _ink = Paint()..strokeCap = StrokeCap.round;
  late final _drawn = List<Offset>.filled(lanes.length, Offset.zero);

  static final _plane = Path()
    ..moveTo(-11, -9)
    ..lineTo(13, 0)
    ..lineTo(-11, 9)
    ..lineTo(-7, 1.5)
    ..lineTo(6, 0)
    ..lineTo(-7, -1.5)
    ..close();
  static final _message = Path()
    ..addRRect(
      RRect.fromRectAndRadius(
        const Rect.fromLTRB(-11, -9, 11, 7),
        const Radius.circular(6),
      ),
    )
    ..moveTo(-7, 6)
    ..lineTo(-8, 11)
    ..lineTo(0, 6)
    ..close();

  @override
  void paint(Canvas canvas, Size size) {
    final now = playback.time;
    var count = 0;
    for (var i = 0; i < lanes.length; i++) {
      final lane = lanes[i];
      final flight = playback[lane.id];
      if (flight == null || now < flight.start || !flight.moving(now)) continue;
      final client = geometry.clients[geometry.slots[i]];
      final provider = geometry.providers[i];
      final inbound = flight.inboundAt(now);
      if (flight.arrival case final end? when now >= end) {
        final t =
            (now - end).inMicroseconds / _RouteFlight.settle.inMicroseconds;
        _ring(
          canvas,
          (inbound ? client : provider).port,
          lane.color,
          4 + 15 * WorkspaceMotion.spatial.transform(t),
          1 - t,
        );
        continue;
      }
      final progress = flight.progress(now, inbound);
      if (progress >= 1) continue;
      final towardHub = progress < .5;
      final branch = towardHub != inbound ? client : provider;
      final leg = towardHub ? progress * 2 : (1 - progress) * 2;
      final t = leg * leg * (3 - 2 * leg);
      final distance = t * branch.metric.length;
      final head = branch.metric.getTangentForOffset(distance)!;
      final scale = math.min(1.0, math.min(leg * 4, (1 - leg) * 5));
      var shared = false;
      for (var j = 0; j < count; j++) {
        if ((_drawn[j] - head.position).distanceSquared < 24 * 24) {
          shared = true;
          break;
        }
      }
      if (shared || scale == 0) continue;
      _drawn[count++] = head.position;
      final color = inbound ? lane.color : colors.primary;
      for (var step = 0; step < 3; step++) {
        final tail = distance + (towardHub ? -1 : 1) * (18 + step * 7) * scale;
        if (tail < 0 || tail > branch.metric.length) break;
        _ink.color = color.withValues(alpha: (.62 - step * .17) * scale);
        canvas.drawCircle(
          branch.metric.getTangentForOffset(tail)!.position,
          (3 - step * .75) * scale,
          _ink,
        );
      }
      canvas.save();
      canvas.translate(head.position.dx, head.position.dy);
      canvas.scale(scale);
      canvas.drawCircle(Offset.zero, 14, _ink..color = colors.surface);
      if (inbound) {
        canvas.drawPath(_message, _ink..color = color);
        _ink.color = colors.onTertiary;
        for (final x in const [-5.0, 0.0, 5.0]) {
          canvas.drawCircle(Offset(x, -1), 1.4, _ink);
        }
      } else {
        canvas.rotate(-head.angle + (towardHub ? 0 : math.pi));
        canvas.drawPath(_plane, _ink..color = color);
      }
      canvas.restore();
    }
  }

  void _ring(
    Canvas canvas,
    Offset center,
    Color color,
    double radius,
    double opacity,
  ) {
    _ink
      ..style = PaintingStyle.stroke
      ..strokeWidth = 2
      ..color = color.withValues(alpha: .72 * opacity);
    canvas.drawCircle(center, radius, _ink);
    _ink.style = PaintingStyle.fill;
  }

  @override
  bool shouldRepaint(_RouteFlights oldDelegate) =>
      geometry != oldDelegate.geometry ||
      colors != oldDelegate.colors ||
      !listEquals(lanes, oldDelegate.lanes) ||
      playback != oldDelegate.playback;
}
