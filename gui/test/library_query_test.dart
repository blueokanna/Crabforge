import 'dart:async';
import 'dart:convert';

import 'package:crabforge/library_query.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('rapid filter changes run only the latest queued scan', () async {
    final scans = LibraryQuery();
    final first = Completer<String>();
    final calls = <String>[];
    final result = scans.load(() {
      calls.add('all');
      return first.future;
    });
    for (final name in ['claude', 'pi', 'codex']) {
      scans.load(() async {
        calls.add(name);
        return jsonEncode({'agent': name, 'text': '文' * 70000});
      });
    }
    expect(calls, ['all']);
    first.completeError(StateError('obsolete filter'));
    final page = await result;
    expect(calls, ['all', 'codex']);
    expect(page['agent'], 'codex');
    expect(page['text'], '文' * 70000);
    scans.dispose();
  });

  test('a failed scan can retry and closing drops queued work', () async {
    final scans = LibraryQuery();
    await expectLater(
      scans.load(() => throw StateError('read failed')),
      throwsStateError,
    );
    expect(await scans.load(() async => '{"total":3}'), {'total': 3});
    final waiting = Completer<String>();
    final result = scans.load(() => waiting.future);
    var started = false;
    scans.load(() async {
      started = true;
      return '{}';
    });
    scans.dispose();
    waiting.complete('discarded');
    await result;
    expect(started, isFalse);
  });
}
