#!/usr/bin/env bash
set -euo pipefail

sdk="${ANDROID_HOME:?Android SDK is required}"
image='system-images;android-35;google_apis;x86_64'
sdkmanager="$sdk/cmdline-tools/latest/bin/sdkmanager"
avdmanager="$sdk/cmdline-tools/latest/bin/avdmanager"
adb="$sdk/platform-tools/adb"
export ANDROID_USER_HOME="$RUNNER_TEMP/crabforge-android"
export ANDROID_AVD_HOME="$ANDROID_USER_HOME/avd"
mkdir -p "$ANDROID_AVD_HOME"
"$sdkmanager" --install 'emulator' 'platform-tools' "$image"
printf 'no\n' | "$avdmanager" create avd --force --name crabforge-ci --package "$image" --device pixel_6 \
  --path "$ANDROID_AVD_HOME/crabforge-ci.avd"
"$sdk/emulator/emulator" -list-avds | grep -Fx 'crabforge-ci'
"$sdk/emulator/emulator" -accel-check

# Keep compilation out of the emulator session. Reuse this exact APK on retry.
target=integration_test/gateway_smoke_test.dart
apk=build/app/outputs/flutter-apk/app-debug.apk
build_log="$RUNNER_TEMP/android-smoke-build.log"
build_apk() {
  flutter build apk --debug --no-pub --target-platform=android-x64 --target="$target" 2>&1 | tee "$build_log"
}
if ! build_apk; then
  grep -Eq 'Received status code (429|50[234]) from server' "$build_log" || exit 1
  echo 'Gradle dependency download failed. Retrying once after 30 seconds.'
  sleep 30
  build_apk
fi
test -s "$apk"
entries=$(unzip -Z1 "$apk")
test "$(awk -F/ '/^lib\// {print $2}' <<<"$entries" | LC_ALL=C sort -u)" = x86_64
libraries=$(grep -E '^lib/[^/]+/[^/]+\.so$' <<<"$entries" | LC_ALL=C sort)
if [[ "$libraries" != $'lib/x86_64/libcrabforge_bridge.so\nlib/x86_64/libflutter.so' ]]; then
  printf 'Unexpected emulator APK libraries\n%s\n' "$libraries" >&2
  exit 1
fi

adb_device=("$adb" -s emulator-5554)
emulator_pid=''
wait_for_emulator_exit() {
  local deadline=$((SECONDS + $1))
  while kill -0 "$emulator_pid" 2>/dev/null; do
    (( SECONDS < deadline )) || return 1
    sleep 1
  done
}

stop_emulator() {
  [[ -n "$emulator_pid" ]] || return 0
  echo 'Stopping the Android emulator.'
  timeout --kill-after=2s 10s "${adb_device[@]}" emu kill >/dev/null 2>&1 || true
  if ! wait_for_emulator_exit 5; then
    kill -TERM -- "-$emulator_pid" 2>/dev/null || true
    if ! wait_for_emulator_exit 5; then
      echo 'Android emulator did not exit after SIGTERM. Sending SIGKILL.'
      kill -KILL -- "-$emulator_pid" 2>/dev/null || true
      if ! wait_for_emulator_exit 5; then
        echo 'Android emulator did not exit within the shutdown deadline.' >&2
        tail -n 60 "$emulator_log" >&2
        return 1
      fi
    fi
  fi
  wait "$emulator_pid" 2>/dev/null || true
  emulator_pid=''
  echo 'Android emulator stopped.'
}
trap 'stop_emulator || exit 1' EXIT

wait_for_boot() {
  timeout --kill-after=5s 300s "${adb_device[@]}" wait-for-device || return 1
  for ((i = 0; i < 90; i++)); do
    if [[ "$(timeout --kill-after=2s 5s "${adb_device[@]}" shell getprop sys.boot_completed | tr -d '\r')" == 1 ]]; then
      timeout --kill-after=2s 10s "${adb_device[@]}" shell input keyevent 82
      return $?
    fi
    sleep 2
  done
  return 1
}

for attempt in 1 2; do
  emulator_log="$RUNNER_TEMP/android-emulator-$attempt.log"
  drive_log="$RUNNER_TEMP/android-driver-$attempt.log"
  # Give this attempt its own process group so escalation only targets its emulator.
  setsid "$sdk/emulator/emulator" -avd crabforge-ci -port 5554 -no-window -no-audio \
    -gpu swiftshader_indirect -no-boot-anim -no-snapshot -wipe-data > "$emulator_log" 2>&1 &
  emulator_pid=$!
  if wait_for_boot; then
    timeout 10s "${adb_device[@]}" logcat -c
    if timeout --kill-after=10s 300s flutter drive -d emulator-5554 --debug --no-dds --no-pub \
        --use-application-binary="$apk" --driver=integration_test/driver.dart --target="$target" \
        2>&1 | tee "$drive_log"; then
      # Flutter can filter native tags out of the driver output.
      device_log="$RUNNER_TEMP/android-logcat-$attempt.log"
      timeout 10s "${adb_device[@]}" logcat -d -v brief > "$device_log"
      if grep -Eq 'local-provider-fixture|[VD]/(ureq(_proto)?|courierust[^:]*)::' "$drive_log" "$device_log"; then
        echo 'Gateway HTTP tracing exposed request data in Android logs.' >&2
        exit 1
      fi
      exit 0
    fi
    timeout --kill-after=2s 10s "${adb_device[@]}" logcat -d -t 160 -s AndroidRuntime Flutter flutter ActivityTaskManager >&2 || true
    if grep -Fq 'Failure Details:' "$drive_log" ||
        ! grep -Eq 'device offline|Service connection disposed|Lost connection to device' "$drive_log"; then
      exit 1
    fi
  fi
  tail -n 60 "$emulator_log" >&2
  stop_emulator
  if [[ "$attempt" == 1 ]]; then
    echo 'Android emulator connection failed. Retrying once with a clean emulator.'
  fi
done
exit 1
