import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:ui' as ui;

import 'package:crabforge/appearance.dart';
import 'package:crabforge/l10n/app_localizations.dart';
import 'package:crabforge/route_activity.dart';
import 'package:crabforge/workspace_motion.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';

Future<void> main() async {
  final path = Platform.environment['CRABFORGE_ROUTE_PROFILE'];
  if (!kProfileMode || path == null) {
    stderr.writeln('Run a profile build with CRABFORGE_ROUTE_PROFILE set.');
    exit(2);
  }
  final binding = WidgetsFlutterBinding.ensureInitialized();
  final attempts = [
    for (final (index, provider) in [
      'openai',
      'deepseek',
      'google',
      'anthropic',
    ].indexed)
      RouteAttempt({
        'id': index + 1,
        'agent': 'codex',
        'at': 0,
        'status': 0,
        'model': 'profile-model',
        'provider': provider,
      }),
  ];
  final active = ValueNotifier(false);
  final capture = GlobalKey();
  runApp(
    MaterialApp(
      theme: workspaceTheme(Brightness.dark, WorkspaceFont.googleSans),
      localizationsDelegates: AppLocalizations.localizationsDelegates,
      supportedLocales: AppLocalizations.supportedLocales,
      home: WorkspaceMotion(
        child: Scaffold(
          body: SingleChildScrollView(
            padding: const EdgeInsets.all(24),
            child: ValueListenableBuilder<bool>(
              valueListenable: active,
              builder: (context, value, _) => value
                  ? RepaintBoundary(
                      key: capture,
                      child: RouteActivity(
                        attempts: attempts,
                        clients: const {'codex': 'Codex'},
                        selected: null,
                        onSelected: (_) {},
                      ),
                    )
                  : const SizedBox(),
            ),
          ),
        ),
      ),
    ),
  );
  await binding.waitUntilFirstFrameRasterized;
  final samples = <ui.FrameTiming>[];
  final collect = samples.addAll;
  var frameCount = 0;
  binding.addPersistentFrameCallback((_) => frameCount++);
  final passes = <Map<String, int>>[];
  final before = ProcessInfo.currentRss;
  binding.addTimingsCallback(collect);
  for (var pass = 0; pass < 5; pass++) {
    active.value = false;
    await Future<void>.delayed(const Duration(milliseconds: 200));
    final start = frameCount;
    active.value = true;
    await Future<void>.delayed(const Duration(milliseconds: 1650));
    final travelEnd = frameCount;
    await Future<void>.delayed(const Duration(milliseconds: 600));
    passes.add({
      'travel_frames': travelEnd - start,
      'waiting_frames': frameCount - travelEnd,
      'rss_bytes': ProcessInfo.currentRss,
    });
  }
  binding.removeTimingsCallback(collect);
  if (samples.isEmpty) exit(1);
  final report = File(path);
  final refresh = View.of(capture.currentContext!).display.refreshRate;
  await report.writeAsString(
    jsonEncode({
      'display_hz': refresh,
      'passes': passes,
      'rss_before_bytes': before,
      'image_cache_bytes': PaintingBinding.instance.imageCache.currentSizeBytes,
      'frames': [
        for (final frame in samples)
          {
            'vsync_us': frame.timestampInMicroseconds(ui.FramePhase.vsyncStart),
            'build_us': frame.buildDuration.inMicroseconds,
            'raster_us': frame.rasterDuration.inMicroseconds,
            'span_us': frame.totalSpan.inMicroseconds,
          },
      ],
    }),
  );
  active.value = false;
  await binding.endOfFrame;
  active.value = true;
  await binding.endOfFrame;
  await Future<void>.delayed(const Duration(milliseconds: 600));
  final boundary =
      capture.currentContext!.findRenderObject()! as RenderRepaintBoundary;
  final image = await boundary.toImage();
  try {
    final bytes = (await image.toByteData(format: ui.ImageByteFormat.png))!;
    await File('${report.path}.png').writeAsBytes(
      bytes.buffer.asUint8List(bytes.offsetInBytes, bytes.lengthInBytes),
    );
  } finally {
    image.dispose();
  }
  exit(0);
}
