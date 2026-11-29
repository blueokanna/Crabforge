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

adb_device=("$adb" -s emulator-5554)
emulator_pid=''
stop_emulator() {
  if [[ -n "$emulator_pid" ]]; then
    timeout 10 "${adb_device[@]}" emu kill >/dev/null 2>&1 || true
    kill "$emulator_pid" 2>/dev/null || true
    wait "$emulator_pid" 2>/dev/null || true
    emulator_pid=''
  fi
}
trap stop_emulator EXIT

wait_for_boot() {
  timeout 300 "${adb_device[@]}" wait-for-device || return 1
  for ((i = 0; i < 90; i++)); do
    if [[ "$(timeout 5 "${adb_device[@]}" shell getprop sys.boot_completed | tr -d '\r')" == 1 ]]; then
      timeout 10 "${adb_device[@]}" shell input keyevent 82
      return $?
    fi
    sleep 2
  done
  return 1
}

for attempt in 1 2; do
  emulator_log="$RUNNER_TEMP/android-emulator-$attempt.log"
  drive_log="$RUNNER_TEMP/android-driver-$attempt.log"
  "$sdk/emulator/emulator" -avd crabforge-ci -port 5554 -no-window -no-audio \
    -gpu swiftshader_indirect -no-boot-anim -no-snapshot -wipe-data > "$emulator_log" 2>&1 &
  emulator_pid=$!
  if wait_for_boot; then
    if timeout 300 flutter drive -d emulator-5554 --debug --no-dds --no-pub \
        --use-application-binary="$apk" --driver=integration_test/driver.dart --target="$target" \
        2>&1 | tee "$drive_log"; then
      exit 0
    fi
    timeout 10 "${adb_device[@]}" logcat -d -t 160 -s AndroidRuntime Flutter flutter ActivityTaskManager >&2 || true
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
