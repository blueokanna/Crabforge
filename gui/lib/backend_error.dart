import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart';

String backendError(Object error) {
  if (error is AnyhowException) {
    return error.message.split('\n\nStack backtrace:').first.trim();
  }
  return error.toString();
}
