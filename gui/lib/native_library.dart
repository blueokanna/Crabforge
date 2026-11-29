import 'dart:io';

import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart';

ExternalLibrary? bundledNativeLibrary() {
  final executable = File(Platform.resolvedExecutable).parent.uri;
  final library = switch (Platform.operatingSystem) {
    'windows' => 'crabforge_bridge.dll',
    'linux' => 'lib/libcrabforge_bridge.so',
    'macos' => '../Frameworks/libcrabforge_bridge.dylib',
    _ => null,
  };
  return library == null
      ? null
      : ExternalLibrary.open(executable.resolve(library).toFilePath());
}
