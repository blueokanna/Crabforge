import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:crabforge/agy_usage.dart';
import 'package:flutter_test/flutter_test.dart';

class _Input extends Fake implements IOSink {
  bool closed = false;
  @override
  Future<void> close() async => closed = true;
}

class _Client extends Fake implements Process {
  final output = StreamController<List<int>>();
  final diagnostics = StreamController<List<int>>();
  final exit = Completer<int>();
  final started = Completer<void>();
  final ready = Completer<void>();
  final _Input input = _Input();
  ProcessSignal? signal;
  late Map<String, String> inherited;

  @override
  Stream<List<int>> get stdout => output.stream;
  @override
  Stream<List<int>> get stderr => diagnostics.stream;
  @override
  Future<int> get exitCode => exit.future;
  @override
  IOSink get stdin => input;

  void finish(int code) {
    exit.complete(code);
    unawaited(output.close());
    unawaited(diagnostics.close());
  }

  @override
  bool kill([ProcessSignal signal = ProcessSignal.sigterm]) {
    this.signal = signal;
    finish(1);
    return true;
  }

  Future<Process> start(
    String executable,
    List<String> arguments, {
    required Map<String, String> environment,
    required bool includeParentEnvironment,
    required String? workingDirectory,
  }) async {
    expect(executable, 'agy');
    expect(arguments, [
      '--settings',
      '{"modelProvider":""}',
      'usage',
      '--output-format',
      'text',
    ]);
    expect(includeParentEnvironment, isFalse);
    expect(workingDirectory, 'isolated');
    inherited = environment;
    started.complete();
    await ready.future;
    return this;
  }
}

void main() {
  const env = {
    'HOME': 'isolated',
    'USERPROFILE': 'isolated',
    'https_proxy': 'local',
    'AGY_CLI_FORCE_FILE_TOKEN_STORAGE': '1',
    'AGY_ADC_AUTH': 'secret',
    'agy_llm_gateway_base_url': 'secret',
    'GOOGLE_API_KEY': 'secret',
    'CODEX_ACCESS_TOKEN': 'secret',
    'ANTHROPIC_AUTH_TOKEN': 'secret',
    'CRABFORGE_GATEWAY_KEY': 'secret',
    'CUSTOM_PROVIDER_CREDENTIAL': 'secret',
    'GEMINI_CLI_CUSTOM_HEADERS': 'secret',
    'COPILOT_PROVIDER_BEARER_TOKEN': 'secret',
    'GEMINI_HOME': 'personal-profile',
    'WAYLAND_DISPLAY': 'wayland-0',
    'TERM': 'xterm-256color',
  };
  const unavailable = (signedOut: false, text: '');

  test(
    'desktop sign-in keeps terminal access without provider credentials',
    () {
      final child = AgyUsage.accountEnvironment(env, interactive: true);
      expect(child.values, isNot(contains('secret')));
      expect(child['GEMINI_HOME'], 'personal-profile');
      expect(child['WAYLAND_DISPLAY'], 'wayland-0');
      expect(child['TERM'], 'xterm-256color');
      expect(child['https_proxy'], 'local');
      expect(env['CUSTOM_PROVIDER_CREDENTIAL'], 'secret');
    },
  );

  final shell = Platform.isWindows
      ? '${Platform.environment['ProgramFiles']}/Git/bin/sh.exe'
      : '/bin/sh';
  test(
    'reused terminals filter their own credentials and preserve CLI input',
    () async {
      const profile = r'''a user's $(unexpanded) $value * [dir]''';
      final command = AgyUsage.terminalCommand('/bin/sh');
      expect(command.join(' '), isNot(contains(profile)));
      final arguments = command.skip(1).toList()
        ..insertAll(4, [
          '-c',
          r'''
          IFS= read -r input || exit 1
          printf '%s\n' "$1" "$2" "$GEMINI_HOME" "$https_proxy" "$input"
          test -z "${CUSTOM_PROVIDER_CREDENTIAL+x}${CRABFORGE_KEY_WORK+x}${GEMINI_API_KEY+x}"
        ''',
          'agy',
        ]);
      Future<(int, String)> launch(String home) async {
        final child = await Process.start(
          shell,
          arguments,
          environment: {
            ...env,
            'GEMINI_HOME': home,
            'CRABFORGE_KEY_WORK': 'secret',
            'GEMINI_API_KEY': 'secret',
          },
          includeParentEnvironment: false,
        );
        final stdout = utf8.decoder.bind(child.stdout).join();
        final stderr = child.stderr.drain<void>();
        child.stdin.add(utf8.encode('terminal input\n'));
        await child.stdin.close();
        final result = await child.exitCode.timeout(const Duration(seconds: 5));
        await stderr;
        return (result, await stdout);
      }

      final (status, text) = await launch(profile);
      expect(status, 0);
      expect(const LineSplitter().convert(text), [
        '--settings',
        AgyUsage.accountSettings,
        profile,
        'local',
        'terminal input',
      ]);
      final (invalid, output) = await launch('dir\nGEMINI_API_KEY=secret');
      expect(invalid, isNot(0));
      expect(output, isEmpty);
    },
    skip: !File(shell).existsSync(),
  );

  test('native usage keeps the profile and proxy, strips credentials and terminal codes', () async {
    final client = _Client()..ready.complete();
    final reader = AgyUsage(start: client.start);
    final report = reader.read('agy', env);
    final bytes = utf8.encode('\x1b[32m剩余 85%\x1b[0m\r\n');
    client.output.add(bytes.sublist(0, 6));
    client.output.add(bytes.sublist(6));
    client.diagnostics.add(utf8.encode('private diagnostic'));
    client.finish(0);
    expect(await report, (signedOut: false, text: '剩余 85%'));
    expect(client.inherited.values, isNot(contains('secret')));
    expect(client.inherited['https_proxy'], 'local');
    expect(client.inherited, isNot(contains('WAYLAND_DISPLAY')));
    expect(client.inherited, isNot(contains('TERM')));
    expect(client.inherited['AGY_CLI_FORCE_FILE_TOKEN_STORAGE'], '1');
    expect(client.inherited['AGY_CLI_DISABLE_AUTO_UPDATE'], 'true');
    expect(client.input.closed, isTrue);
    expect(client.signal, isNull);
    expect(await reader.read('agy', env), unavailable);
  });

  test('failed commands reveal only the official sign-in condition', () async {
    for (final signedOut in [false, true]) {
      final client = _Client()..ready.complete();
      final report = AgyUsage(start: client.start).read('agy', env);
      client.output.add(utf8.encode('partial private output'));
      client.diagnostics.add(
        utf8.encode(
          signedOut
              ? 'Error: Please sign in to view account usage. Launch the CLI without arguments to sign in.'
              : 'Error: private diagnostic',
        ),
      );
      client.finish(1);
      expect(await report, (signedOut: signedOut, text: ''));
    }
  });

  test('either pipe exceeding 64 KiB terminates a client still writing to the other pipe', () async {
    for (final overflowOutput in [true, false]) {
      final client = _Client()..ready.complete();
      final report = AgyUsage(start: client.start).read('agy', env);
      client.output.add(Uint8List(65536));
      client.diagnostics.add(Uint8List(65536));
      (overflowOutput ? client.output : client.diagnostics).add([1]);
      expect(await report.timeout(const Duration(seconds: 2)), unavailable);
      expect(client.signal, ProcessSignal.sigkill);
    }
  });

  test(
    'timeout and dismissal terminate the child, including a delayed launch',
    () async {
      for (final mode in ['timeout', 'cancel', 'late']) {
        final client = _Client();
        final reader = AgyUsage(
          start: client.start,
          timeout: const Duration(milliseconds: 100),
        );
        final report = reader.read('agy', env);
        await client.started.future;
        if (mode == 'late') reader.cancel();
        client.ready.complete();
        if (mode == 'cancel') {
          await Future<void>.delayed(Duration.zero);
          expect(client.input.closed, isTrue);
          reader.cancel();
        }
        expect(await report, unavailable);
        expect(client.signal, ProcessSignal.sigkill);
        reader.cancel();
      }
    },
  );
}
