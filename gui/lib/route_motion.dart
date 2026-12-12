part of 'route_activity.dart';

typedef _RouteLane = ({int id, int request, bool pending, Color color});

class _RouteFlight {
  _RouteFlight(this.start, {required bool pending})
    : resolved = pending ? null : start;

  static const travel = Duration(milliseconds: 1060);
  static const settle = Duration(milliseconds: 420);

  final Duration start;
  Duration? resolved;

  Duration get reachesProvider => start + travel;

  Duration? get settlesAt {
    final result = resolved;
    if (result == null) return null;
    return (result > reachesProvider ? result : reachesProvider) + settle;
  }

  double position(Duration time) =>
      ((time - start).inMicroseconds / travel.inMicroseconds).clamp(0, 1);

  double arrival(Duration time) {
    final end = settlesAt;
    return end == null
        ? 0
        : (1 + (time - end).inMicroseconds / settle.inMicroseconds).clamp(0, 1);
  }

  bool moving(Duration time) => time < (settlesAt ?? reachesProvider);
}

class _RoutePlayback extends ChangeNotifier {
  final _flights = <int, _RouteFlight>{};
  MotionClock? _clock;
  bool _listening = false;
  bool enabled = false;

  Duration get time => _clock!.time;
  _RouteFlight? operator [](int id) => _flights[id];

  void bind(MotionClock clock, bool enabled) {
    if (_clock == clock && this.enabled == enabled) return;
    _listen(false);
    _flights.clear();
    _clock = clock;
    this.enabled = enabled;
  }

  void update(List<_RouteLane> lanes, Set<int> arrivals) {
    if (!enabled) return;
    _flights.removeWhere((id, _) => !lanes.any((lane) => lane.id == id));
    final now = time;
    // Polls can deliver a whole fallback chain at once, newest attempt first.
    // Show attempts in dispatch order within a request. Separate requests travel concurrently.
    final ordered = lanes.toList()..sort((a, b) => a.id.compareTo(b.id));
    final nextStart = <int, Duration>{};
    for (final lane in ordered) {
      final flight = _flights[lane.id];
      if (flight == null) {
        if (lane.pending || arrivals.contains(lane.id)) {
          final start = nextStart[lane.request] ?? now;
          _flights[lane.id] = _RouteFlight(start, pending: lane.pending);
        }
      } else if (!lane.pending) {
        flight.resolved ??= now;
      }
      if (_flights[lane.id] case final active?) {
        final following = active.start + const Duration(milliseconds: 140);
        if (following > now) nextStart[lane.request] = following;
      }
    }
    _listen(_flights.values.any((flight) => flight.moving(now)));
  }

  void _listen(bool listen) {
    if (_listening == listen) return;
    _listening = listen;
    if (listen) {
      _clock!.addListener(_tick);
    } else {
      _clock!.removeListener(_tick);
    }
  }

  void _tick() {
    notifyListeners();
    final now = time;
    _listen(_flights.values.any((flight) => flight.moving(now)));
  }

  @override
  void dispose() {
    _listen(false);
    super.dispose();
  }
}

// Both branches use a cubic with evenly spaced x control points and horizontal
// tangents at the ends. Its x position is linear and y follows smoothstep.
class _RouteTrack {
  const _RouteTrack(this.start, this.end, this.left, this.right, this.center);

  final Offset start, end;
  final double left, right, center;

  void branch(Path rail, {required bool incoming}) {
    final from = incoming ? start : Offset(right, center);
    final to = incoming ? Offset(left, center) : end;
    final third = (to.dx - from.dx) / 3;
    rail
      ..moveTo(from.dx, from.dy)
      ..cubicTo(from.dx + third, from.dy, to.dx - third, to.dy, to.dx, to.dy);
  }

  // Align concurrent flights on shared rails, even for very different row heights.
  Offset point(double fraction) {
    if (start.dx == end.dx) {
      return Offset(start.dx, start.dy + (end.dy - start.dy - 6) * fraction);
    }
    if (fraction < .3) {
      final t = fraction / .3;
      return Offset(
        start.dx + (left - start.dx) * t,
        start.dy + (center - start.dy) * t * t * (3 - 2 * t),
      );
    }
    if (fraction <= .7) {
      return Offset(left + (right - left) * (fraction - .3) / .4, center);
    }
    final t = (fraction - .7) / .3;
    return Offset(
      right + (end.dx - right) * t,
      center + (end.dy - center) * t * t * (3 - 2 * t),
    );
  }
}

class _RouteGeometry {
  _RouteGeometry(
    this.size,
    this.horizontal,
    this.rowHeight,
    this.counts,
    this.slots,
    double gap,
    double hub,
    double verticalGap,
  ) {
    if (horizontal) {
      final left = (size.width - hub) / 2;
      final right = left + hub;
      final center = size.height / 2 + 27;
      final drawnCallers = <int>{};
      final drawnProviders = <int>{};
      for (final (caller, provider) in slots) {
        final start =
            size.height / 2 + (caller + .5 - counts.$1 / 2) * rowHeight;
        final end =
            size.height / 2 + (provider + .5 - counts.$2 / 2) * rowHeight;
        final track = _RouteTrack(
          Offset(left - gap + 2, start),
          Offset(right + gap - 2, end),
          left,
          right,
          center,
        );
        tracks.add(track);
        final rail = Path();
        if (drawnCallers.add(caller)) {
          track.branch(rail, incoming: true);
        }
        if (drawnProviders.add(provider)) {
          track.branch(rail, incoming: false);
        }
        rails.add(rail);
      }
      trunk = Path()
        ..moveTo(left, center)
        ..lineTo(right, center);
    } else {
      final x = size.width - 26;
      final start = Offset(x, rowHeight - 2);
      final end = Offset(x, rowHeight * 2 + verticalGap * 2 + 2);
      rails.add(
        Path()
          ..moveTo(x, start.dy)
          ..lineTo(x, end.dy),
      );
      tracks.add(_RouteTrack(start, end, x, x, 0));
    }
  }

  final Size size;
  final bool horizontal;
  final double rowHeight;
  final (int, int) counts;
  final List<(int, int)> slots;
  final rails = <Path>[];
  final tracks = <_RouteTrack>[];
  Path? trunk;

  bool matches(
    Size size,
    bool horizontal,
    double rowHeight,
    (int, int) counts,
    List<(int, int)> slots,
  ) =>
      this.size == size &&
      this.horizontal == horizontal &&
      this.rowHeight == rowHeight &&
      this.counts == counts &&
      listEquals(this.slots, slots);
}

class _RouteRail extends CustomPainter {
  _RouteRail(this.geometry, this.lanes, this.colors);

  final _RouteGeometry geometry;
  final List<_RouteLane> lanes;
  final ColorScheme colors;

  @override
  void paint(Canvas canvas, Size size) {
    final ink = Paint()
      ..style = PaintingStyle.stroke
      ..strokeCap = StrokeCap.round;
    if (geometry.trunk case final trunk?) {
      ink
        ..strokeWidth = 10
        ..color = colors.onPrimaryContainer.withValues(alpha: .08);
      canvas.drawPath(trunk, ink);
      ink
        ..strokeWidth = 1.5
        ..color = colors.onPrimaryContainer.withValues(alpha: .32);
      canvas.drawPath(trunk, ink);
    }
    final providers = <int>{};
    for (var i = 0; i < lanes.length; i++) {
      final lane = lanes[i];
      final rail = geometry.rails[i];
      ink
        ..strokeWidth = 8
        ..color = lane.color.withValues(alpha: .10);
      canvas.drawPath(rail, ink);
      ink
        ..strokeWidth = lane.pending ? 2.5 : 1.5
        ..color = Color.alphaBlend(
          lane.color.withValues(alpha: lane.pending ? .84 : .48),
          colors.outlineVariant,
        );
      canvas.drawPath(rail, ink);
      if (!providers.add(geometry.slots[i].$2)) continue;
      canvas.drawCircle(
        geometry.tracks[i].end,
        lane.pending ? 3 : 2.5,
        ink..style = PaintingStyle.fill,
      );
      ink.style = PaintingStyle.stroke;
    }
  }

  @override
  bool shouldRepaint(_RouteRail oldDelegate) =>
      geometry != oldDelegate.geometry ||
      colors != oldDelegate.colors ||
      !listEquals(lanes, oldDelegate.lanes);
}

class _RouteCrabs extends CustomPainter {
  _RouteCrabs(this.geometry, this.lanes, this.colors, this.playback, this.inset)
    : super(repaint: playback);

  final _RouteGeometry geometry;
  final List<_RouteLane> lanes;
  final ColorScheme colors;
  final _RoutePlayback playback;
  final double inset;
  final _ink = Paint()..strokeCap = StrokeCap.round;
  late final _drawn = List<Offset>.filled(lanes.length, Offset.zero);

  static final _shell = RRect.fromRectAndRadius(
    const Rect.fromLTRB(-7.5, -4.5, 7.5, 5),
    const Radius.elliptical(6, 4),
  );
  static final _claw = Path()
    ..moveTo(0, 0)
    ..cubicTo(1, -5, 6, -7, 8, -5.6)
    ..quadraticBezierTo(7.3, -3.8, 5, -2.7)
    ..quadraticBezierTo(7, -2.8, 8.5, -3.9)
    ..cubicTo(9.2, -.6, 5.8, 2.8, 2, 2.4)
    ..close();

  @override
  void paint(Canvas canvas, Size size) {
    final now = playback.time;
    canvas.save();
    canvas.translate(-inset, 0);
    var count = 0;
    for (var i = 0; i < lanes.length; i++) {
      final lane = lanes[i];
      final flight = playback[lane.id];
      if (flight == null || now < flight.start) continue;
      final arrival = flight.arrival(now);
      if (arrival == 1) continue;
      final track = geometry.tracks[i];
      final progress = flight.position(now);
      final fraction = progress * progress * (3 - 2 * progress);
      final position = track.point(fraction);
      var shared = false;
      for (var j = 0; j < count; j++) {
        if ((_drawn[j] - position).distanceSquared < 24 * 24) {
          shared = true;
          break;
        }
      }
      if (shared && arrival == 0) continue;
      if (!shared) _drawn[count++] = position;
      final blend = arrival == 0
          ? 0.0
          : WorkspaceMotion.effects.transform(arrival);
      final color = blend == 0
          ? colors.primary
          : Color.lerp(colors.primary, lane.color, blend)!;
      final remaining = 1 - blend;
      if (arrival > 0) {
        final end = track.end;
        _ink
          ..style = PaintingStyle.stroke
          ..strokeWidth = 2
          ..color = color.withValues(alpha: .7 * remaining);
        final expansion = WorkspaceMotion.spatial.transform(arrival);
        canvas.drawCircle(end, 4 + 14 * expansion, _ink);
        _ink.color = color.withValues(alpha: .26 * remaining);
        canvas.drawCircle(end, 4 + 22 * expansion, _ink);
        _ink.style = PaintingStyle.fill;
        if (shared) continue;
      } else if (progress < 1 && fraction > 0) {
        final strength = math.sin(math.pi * progress);
        for (var step = 1; step <= 3; step++) {
          final tail = fraction - (.045 + step * .026) * strength;
          if (tail <= 0) break;
          _ink.color = color.withValues(alpha: (.68 - .16 * step) * strength);
          canvas.drawCircle(track.point(tail), 3.5 - .6 * step, _ink);
        }
      }
      final swing =
          math.sin(progress * math.pi * 12) * (1 - progress * progress);
      canvas.save();
      canvas.translate(position.dx, position.dy - swing * 1.5);
      if (!geometry.horizontal) {
        canvas.rotate(math.pi / 2);
      } else if (fraction > 0 && fraction < 1) {
        final last = track.point(math.max(0, fraction - .005));
        canvas.rotate(
          math.atan2(position.dy - last.dy, position.dx - last.dx) * .33,
        );
      }
      canvas.scale(.74 + remaining * .26);
      _drawCrab(canvas, color, swing, remaining);
      canvas.restore();
    }
    canvas.restore();
  }

  void _drawCrab(Canvas canvas, Color color, double swing, double alpha) {
    _ink.color = colors.surface.withValues(alpha: alpha);
    canvas.drawOval(const Rect.fromLTRB(-17, -11, 17, 11), _ink);
    _ink
      ..color = color.withValues(alpha: alpha)
      ..strokeWidth = 1.55;
    for (final side in const [-1.0, 1.0]) {
      canvas.save();
      canvas.scale(side, 1);
      for (var step = 0; step < 3; step++) {
        final y = step * 2.25;
        canvas.drawLine(
          Offset(5, y),
          Offset(10.8 - step, y + 3 + side * swing * (1 - step)),
          _ink,
        );
      }
      canvas.translate(6.5, -1.6);
      canvas.rotate(-.15 + swing * .24 * side);
      canvas.drawPath(_claw, _ink);
      canvas.restore();
    }
    canvas.drawRRect(_shell, _ink);
    canvas.drawCircle(const Offset(-3.8, -4.4), 2, _ink);
    canvas.drawCircle(const Offset(3.8, -4.4), 2, _ink);
    _ink.color = colors.surface.withValues(alpha: alpha);
    canvas.drawCircle(const Offset(-3.8, -4.4), .85, _ink);
    canvas.drawCircle(const Offset(3.8, -4.4), .85, _ink);
  }

  @override
  bool shouldRepaint(_RouteCrabs oldDelegate) =>
      inset != oldDelegate.inset ||
      geometry != oldDelegate.geometry ||
      colors != oldDelegate.colors ||
      !listEquals(lanes, oldDelegate.lanes) ||
      playback != oldDelegate.playback;
}
