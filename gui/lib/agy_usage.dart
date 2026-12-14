import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

typedef AgyReport = ({bool signedOut, String text});
typedef AgyProcessStart = Future<Process> Function(
  String executable,
  List<String> arguments, {
  required Map<String, String> environment,
  required bool includeParentEnvironment,
  required String? workingDirectory,
});

/// A single user-initiated reading from the official client. No account files
/// are opened by the desktop app and diagnostics stay out of the display.
class AgyUsage {
  AgyUsage({
    this.timeout = const Duration(seconds: 15),
    this.start = Process.start,
  });

  final Duration timeout;
  final AgyProcessStart start;
  static const accountSettings = '{"modelProvider":""}';
  static const _unavailable = (signedOut: false, text: '');
  // Pass only runtime, native profile, trust store and network settings. The
  // desktop can inherit arbitrary provider keys, including user-defined names.
  static const _allowed = {
    'PATH',
    'PATHEXT',
    'SYSTEMROOT',
    'SYSTEMDRIVE',
    'WINDIR',
    'COMSPEC',
    'TEMP',
    'TMP',
    'TMPDIR',
    'USERPROFILE',
    'HOME',
    'HOMEDRIVE',
    'HOMEPATH',
    'USERNAME',
    'USER',
    'LOGNAME',
    'APPDATA',
    'LOCALAPPDATA',
    'PROGRAMDATA',
    'PROGRAMFILES',
    'PROGRAMFILES(X86)',
    'LANG',
    'LC_ALL',
    'LC_CTYPE',
    'TZ',
    'XDG_CONFIG_HOME',
    'XDG_DATA_HOME',
    'XDG_CACHE_HOME',
    'XDG_RUNTIME_DIR',
    'DBUS_SESSION_BUS_ADDRESS',
    'HTTP_PROXY',
    'HTTPS_PROXY',
    'NO_PROXY',
    'ALL_PROXY',
    'SSL_CERT_FILE',
    'SSL_CERT_DIR',
    'GEMINI_HOME',
    'AGY_CLI_FORCE_FILE_TOKEN_STORAGE',
  };
  static const _terminal = {
    'TERM',
    'COLORTERM',
    'TERM_PROGRAM',
    'SHELL',
    'DISPLAY',
    'WAYLAND_DISPLAY',
    'XAUTHORITY',
    'XDG_CURRENT_DESKTOP',
    'XDG_SESSION_TYPE',
    'XDG_DATA_DIRS',
    'AGY_CLI_DISABLE_AUTO_UPDATE',
  };

  static Map<String, String> accountEnvironment(
    Map<String, String> source, {
    bool interactive = false,
  }) => {
    for (final entry in source.entries)
      if (_allowed.contains(entry.key.toUpperCase()) ||
          interactive && _terminal.contains(entry.key.toUpperCase()))
        entry.key: entry.value,
  };

  // A terminal server may supply its own environment after Process.start.
  // Filter again inside the terminal. Only variable names and fixed arguments
  // enter command history. Send values (including authenticated proxies) over
  // a pipe and restore the terminal's stdin for the interactive CLI.
  static List<String> terminalCommand(String executable) {
    final names = {
      ..._allowed,
      ..._terminal,
      'http_proxy',
      'https_proxy',
      'all_proxy',
      'no_proxy',
    }..remove('PROGRAMFILES(X86)');
    final fields = names.map((name) => '\${$name+"$name=\$$name"}').join(' ');
    // A blank line commits a complete environment. Reject multiline values
    // before writing them so they cannot introduce another assignment.
    final script =
        r'''exec 3<&0; { nl=$(printf '\nx'); nl=${nl%x}; '''
        'for pair in $fields; do '
        r'''case "$pair" in *"$nl"*) exit 1;; esac; '''
        r'''printf '%s\n' "$pair" || exit 1; done; printf '\n'; } | '''
        r'''/usr/bin/env -i /bin/sh -c 'while IFS= read -r pair; do '''
        r'''if [ -z "$pair" ]; then exec "$@" <&3 3<&-; fi; '''
        r'''export "$pair" || exit 1; done; exit 1' agy "$@"''';
    return [
      '/bin/sh',
      '-c',
      script,
      'agy',
      executable,
      '--settings',
      accountSettings,
    ];
  }

  Process? _child;
  bool _cancelled = false;
  bool _started = false;

  void cancel() {
    _cancelled = true;
    _child?.kill(ProcessSignal.sigkill);
    _child = null;
  }

  static Future<String> _readPipe(Stream<List<int>> pipe) async {
    final bytes = BytesBuilder(copy: false);
    await for (final chunk in pipe) {
      if (bytes.length + chunk.length > 64 * 1024) {
        throw const FormatException('Antigravity usage output too large');
      }
      bytes.add(chunk);
    }
    return utf8
        .decode(bytes.takeBytes(), allowMalformed: true)
        .replaceAll(RegExp(r'\x1b\[[0-?]*[ -/]*[@-~]'), '')
        .replaceAll(RegExp(r'[\x00-\x08\x0b-\x1f\x7f]'), '')
        .trim();
  }

  Future<AgyReport> read(
    String executable,
    Map<String, String> environment,
  ) async {
    if (_started || _cancelled) return _unavailable;
    _started = true;
    try {
      return await _run(executable, environment).timeout(timeout);
    } on Exception {
      cancel();
      return _unavailable;
    }
  }

  Future<AgyReport> _run(
    String executable,
    Map<String, String> environment,
  ) async {
    final home = environment[Platform.isWindows ? 'USERPROFILE' : 'HOME'];
    if (home == null || home.isEmpty) return _unavailable;
    final child = await start(
      executable,
      const ['--settings', accountSettings, 'usage', '--output-format', 'text'],
      environment: {
        ...accountEnvironment(environment),
        'NO_COLOR': '1',
        'AGY_CLI_DISABLE_AUTO_UPDATE': 'true',
      },
      includeParentEnvironment: false,
      workingDirectory: home,
    );
    _child = child;
    if (_cancelled) cancel();
    // Drain both pipes concurrently and stop immediately if either exceeds
    // its limit, even if the other one is still waiting for the process.
    final result = await Future.wait<Object?>([
      child.exitCode,
      _readPipe(child.stdout),
      _readPipe(child.stderr),
      child.stdin.close(),
    ], eagerError: true);
    _child = null;
    if (_cancelled) return _unavailable;
    if (result[0] == 0) return (signedOut: false, text: result[1] as String);
    final diagnostic = (result[2] as String).toLowerCase();
    return (
      signedOut: diagnostic.contains('sign in to view account usage'),
      text: '',
    );
  }
}
