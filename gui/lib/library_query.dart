import 'dart:convert';

import 'package:flutter/foundation.dart';

typedef LibraryResult = Map<String, dynamic>;

LibraryResult _decode(String raw) => jsonDecode(raw) as LibraryResult;

/// Keep sorting and conversion of large reports in the decoding isolate too.
/// Use a top-level or static function to avoid capturing widget state.
Future<T> decodeLibraryView<T>(
  String raw,
  T Function(LibraryResult) project,
) async {
  T decode(String text) => project(_decode(text));
  return raw.length > 65536 ? compute(decode, raw) : decode(raw);
}

Future<LibraryResult> decodeLibraryResult(String raw) =>
    decodeLibraryView(raw, _identity);

LibraryResult _identity(LibraryResult data) => data;

/// Each dialog runs one native scan at a time. Changes while it runs replace
/// the queued request, including changes during background JSON decoding.
class LibraryQuery {
  Future<LibraryResult>? _running;
  Future<String> Function()? _next;
  bool _disposed = false;

  Future<LibraryResult> load(Future<String> Function() read) {
    assert(!_disposed);
    _next = read;
    return _running ??= _drain();
  }

  Future<LibraryResult> _drain() async {
    try {
      while (!_disposed) {
        final read = _next!;
        _next = null;
        try {
          final raw = await Future.sync(read);
          if (_disposed || _next != null) continue;
          final result = await decodeLibraryResult(raw);
          if (_next == null) return result;
        } catch (_) {
          if (!_disposed && _next == null) rethrow;
        }
      }
      return const {};
    } finally {
      _running = null;
    }
  }

  void dispose() {
    _disposed = true;
    _next = null;
  }
}
