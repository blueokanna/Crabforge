// From gui, run `flutter test --no-pub tool/generate_icons.dart` to regenerate
// from assets/crabforge{,-small}.svg with the project's Flutter SVG renderer.
// Add --dart-define=CHECK_ICONS=true to check the files without writing them.
import 'dart:io';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter_svg/flutter_svg.dart';
import 'package:flutter_test/flutter_test.dart';

Future<Uint8List> render(
  PictureInfo artwork,
  int size, {
  bool mac = false,
}) async {
  final scale = size < 512 ? 4 : 1;
  final recorder = ui.PictureRecorder();
  final canvas = ui.Canvas(recorder)..scale(size * scale / 512);
  if (mac) {
    const bounds = ui.Rect.fromLTWH(50, 50, 412, 412);
    final tile = ui.RSuperellipse.fromRectAndRadius(
      bounds,
      const ui.Radius.circular(94),
    );
    canvas.drawRSuperellipse(
      tile,
      ui.Paint()
        ..shader = ui.Gradient.linear(bounds.topCenter, bounds.bottomCenter, [
          const ui.Color(0xff39445f),
          const ui.Color(0xff141b32),
        ]),
    );
    canvas.drawRSuperellipse(
      tile.deflate(1.5),
      ui.Paint()
        ..style = ui.PaintingStyle.stroke
        ..strokeWidth = 3
        ..shader = ui.Gradient.linear(bounds.topCenter, bounds.bottomCenter, [
          const ui.Color(0x44ffffff),
          const ui.Color(0x00ffffff),
        ]),
    );
    canvas.translate(256, 256);
    canvas.scale(.75);
    canvas.translate(-256, -256);
  }
  canvas.scale(512 / artwork.size.width);
  canvas.drawPicture(artwork.picture);
  var image = await rasterize(recorder, size * scale);
  if (scale > 1) {
    final downsample = ui.PictureRecorder();
    ui.Canvas(downsample)
      ..scale(1 / scale)
      ..drawImage(
        image,
        ui.Offset.zero,
        ui.Paint()..filterQuality = ui.FilterQuality.medium,
      );
    image.dispose();
    image = await rasterize(downsample, size);
  }
  try {
    final pixels = await image.toByteData();
    int alphaAt(int x, int y) => pixels!.getUint8((size * y + x) * 4 + 3);
    for (final x in [0, size - 1]) {
      for (final y in [0, size - 1]) {
        expect(alphaAt(x, y), 0, reason: '$size px corner ($x, $y)');
      }
    }
    expect(alphaAt(size ~/ 2, size ~/ 2), 255, reason: '$size px center');
    final bytes = await image.toByteData(format: ui.ImageByteFormat.png);
    return Uint8List.sublistView(bytes!);
  } finally {
    image.dispose();
  }
}

Future<ui.Image> rasterize(ui.PictureRecorder recorder, int size) async {
  final picture = recorder.endRecording();
  final image = await picture.toImage(size, size);
  picture.dispose();
  return image;
}

// Windows uses zero to encode the 256 px directory entry. Each frame is PNG.
Uint8List windowsIcon(Map<int, Uint8List> frames) {
  final header = ByteData(6 + 16 * frames.length)
    ..setUint16(2, 1, Endian.little)
    ..setUint16(4, frames.length, Endian.little);
  var entry = 6;
  var offset = header.lengthInBytes;
  frames.forEach((size, bytes) {
    header
      ..setUint8(entry, size % 256)
      ..setUint8(entry + 1, size % 256)
      ..setUint16(entry + 4, 1, Endian.little)
      ..setUint16(entry + 6, 32, Endian.little)
      ..setUint32(entry + 8, bytes.length, Endian.little)
      ..setUint32(entry + 12, offset, Endian.little);
    entry += 16;
    offset += bytes.length;
  });
  final output = BytesBuilder()..add(header.buffer.asUint8List());
  frames.values.forEach(output.add);
  return output.takeBytes();
}

void emit(String path, Uint8List bytes) {
  final file = File(path);
  if (const bool.fromEnvironment('CHECK_ICONS')) {
    expect(file.readAsBytesSync(), orderedEquals(bytes), reason: path);
  } else {
    file.writeAsBytesSync(bytes);
  }
}

void main() {
  test('Render Crabforge desktop artwork', () async {
    Future<PictureInfo> load(String name) => vg.loadPicture(
      SvgStringLoader(File('../assets/$name.svg').readAsStringSync()),
      null,
    );
    final artwork = await load('crabforge');
    final small = await load('crabforge-small');
    try {
      emit('../assets/crabforge.png', await render(artwork, 2048));
      emit('../assets/crabforge-mark.png', await render(artwork, 512));
      final frames = {
        for (final size in [16, 20, 24, 32, 40, 48, 64, 96, 128, 256])
          size: await render(size <= 24 ? small : artwork, size),
      };
      emit('windows/runner/resources/app_icon.ico', windowsIcon(frames));
      const catalog = 'macos/Runner/Assets.xcassets/AppIcon.appiconset';
      for (final size in [16, 32, 64, 128, 256, 512, 1024]) {
        emit(
          '$catalog/app_icon_$size.png',
          await render(size <= 32 ? small : artwork, size, mac: true),
        );
      }
    } finally {
      artwork.picture.dispose();
      small.picture.dispose();
    }
  });
}
