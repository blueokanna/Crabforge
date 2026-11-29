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
"$sdk/emulator/emulator" -avd crabforge-ci -port 5554 -no-window -no-audio \
  -gpu swiftshader_indirect -no-boot-anim -no-snapshot > "$RUNNER_TEMP/android-emulator.log" 2>&1 &
emulator_pid=$!
trap '"$adb" -s emulator-5554 emu kill >/dev/null 2>&1 || kill "$emulator_pid" 2>/dev/null || true' EXIT

if ! timeout 300 "$adb" -s emulator-5554 wait-for-device; then
  tail -n 60 "$RUNNER_TEMP/android-emulator.log" >&2
  exit 1
fi
for ((i = 0; i < 90; i++)); do
  if [[ "$("$adb" -s emulator-5554 shell getprop sys.boot_completed | tr -d '\r')" == 1 ]]; then
    "$adb" -s emulator-5554 shell input keyevent 82
    # The integration driver reports test results directly from the device.
    if flutter drive -d emulator-5554 --debug --no-dds \
        --driver=integration_test/driver.dart --target=integration_test/gateway_smoke_test.dart; then
      exit 0
    fi
    "$adb" -s emulator-5554 logcat -d -s AndroidRuntime Flutter flutter ActivityTaskManager >&2
    exit 1
  fi
  sleep 2
done
tail -n 60 "$RUNNER_TEMP/android-emulator.log" >&2
exit 1
