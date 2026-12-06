# Drive the Android app on the emulator for tests and README screenshots (Git Bash).
#
#   source tools/android-test.sh
#   rr_boot                       # start the AVD reporoost-test headless and wait for it
#   rr_install                    # adb install -r dist/RepoRoost-Android-<version>.apk (keeps the app's data)
#   rr_start                      # open the app
#   rr_tap "Check for updates"    # tap the view whose text (or content description) is this
#   rr_hold "neovim"              # tap and hold (long press) it
#   rr_pull                       # pull the list down (refresh)
#   rr_shot shot.png              # screenshot to a file
#   rr_text                       # every text on screen (from a UI dump)
#   rr_kill                       # shut the emulator down
#
# Notes: GitHub's unauthenticated limit is 60 API calls an hour; the release feed (used for most
# projects) does not count. The first check after boot often fails: the emulator's network comes up
# a few seconds late. To reset the app: adb uninstall io.github.aregar.reporoost.

export MSYS_NO_PATHCONV=1
RR_SDK="${ANDROID_HOME:-$LOCALAPPDATA/Android/Sdk}"
RR_ADB="$RR_SDK/platform-tools/adb.exe"
RR_PKG=io.github.aregar.reporoost
RR_HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

rr_adb() { "$RR_ADB" "$@"; }

rr_boot() {
    ("$RR_SDK/emulator/emulator.exe" -avd reporoost-test -no-window -no-audio -no-boot-anim -no-snapshot -gpu swiftshader_indirect >/dev/null 2>&1 &)
    rr_adb wait-for-device
    for _ in $(seq 1 80); do
        [ "$(rr_adb shell getprop sys.boot_completed | tr -d '\r')" = "1" ] && return 0
        rr_adb shell sleep 3
    done
    echo "the emulator did not finish booting" >&2
    return 1
}

rr_install() {
    local apk
    apk=$(ls -t "$RR_HERE"/dist/RepoRoost-Android-*.apk | head -1)
    rr_adb install -r "$(cygpath -w "$apk")"
}

rr_start() { rr_adb shell am start -n "$RR_PKG/.MainActivity" >/dev/null; sleep 3; }

rr_stop() { rr_adb shell am force-stop "$RR_PKG"; }

rr_shot() { rr_adb exec-out screencap -p > "$1"; }

# The UI as XML (uiautomator dump), on stdout.
rr_dump() {
    rr_adb shell uiautomator dump /sdcard/rr-ui.xml >/dev/null 2>&1
    rr_adb exec-out cat /sdcard/rr-ui.xml
}

# Every text on screen, one per line.
rr_text() { rr_dump | grep -o 'text="[^"]*"' | sed 's/^text="//; s/"$//' | grep -v '^$'; }

# Centre "x y" of the first view whose text contains $1 (else whose content-desc does).
rr_find() {
    local nodes line
    nodes=$(rr_dump | tr '>' '\n')
    for attr in text content-desc; do
        line=$(printf '%s\n' "$nodes" | awk -v n="$1" -v a="$attr" '{ if (match($0, " " a "=\"[^\"]*\"")) { t = substr($0, RSTART, RLENGTH); if (index(t, n)) { print; exit } } }')
        [ -n "$line" ] && break
    done
    printf '%s\n' "$line" | grep -F 'bounds=' \
        | sed -E 's/.*bounds="\[([0-9]+),([0-9]+)\]\[([0-9]+),([0-9]+)\]".*/\1 \2 \3 \4/' \
        | awk '{ printf "%d %d\n", ($1 + $3) / 2, ($2 + $4) / 2 }'
}

rr_tap() {
    local xy
    xy=$(rr_find "$1")
    [ -z "$xy" ] && { echo "not on screen: $1" >&2; return 1; }
    rr_adb shell input tap $xy
    sleep 1
}

# Tap and hold (1.5 s), e.g. a tab pill for its menu, or a project to drag it.
rr_hold() {
    local xy
    xy=$(rr_find "$1")
    [ -z "$xy" ] && { echo "not on screen: $1" >&2; return 1; }
    rr_adb shell input swipe $xy $xy 1500
    sleep 1
}

# Tap-and-hold drag from the view with text $1 to (x, y): DOWN, wait, a few MOVE steps, UP.
# (input draganddrop does not hold long enough to start a drag.)
rr_drag() {
    local x0 y0
    read -r x0 y0 <<<"$(rr_find "$1")"
    rr_adb shell "input motionevent DOWN $x0 $y0; sleep 1.5; input motionevent MOVE $(( (x0 + $2) / 2 )) $(( (y0 + $3) / 2 )); sleep 0.3; input motionevent MOVE $2 $3; sleep 0.5; input motionevent UP $2 $3"
    sleep 1
}

# Pull the list down to refresh: about 116 dp of finger travel (64 dp pull at half speed).
rr_pull() {
    local x=540 y=800
    rr_adb shell "input motionevent DOWN $x $y; input motionevent MOVE $x $((y + 140)); input motionevent MOVE $x $((y + 280)); input motionevent MOVE $x $((y + 420)); input motionevent UP $x $((y + 420))"
}

# Type text into the focused field (spaces become %s).
rr_type() { rr_adb shell input text "${1// /%s}"; }

rr_back() { rr_adb shell input keyevent BACK; sleep 1; }

# Wait (up to $2 seconds, default 60) until some text on screen contains $1.
rr_wait() {
    local limit=${2:-60}
    for _ in $(seq 1 "$limit"); do
        rr_text | grep -qi -- "$1" && return 0
        sleep 1
    done
    echo "timed out waiting for: $1" >&2
    return 1
}

# Clean status bar for screenshots (and rr_demo_off afterwards).
rr_demo_on() {
    rr_adb shell settings put global sysui_demo_allowed 1
    for c in "enter" "clock -e hhmm 1200" "battery -e level 100 -e plugged false" "network -e wifi show -e level 4" "notifications -e visible false"; do
        set -- $c
        rr_adb shell am broadcast -a com.android.systemui.demo -e command "$@" >/dev/null
    done
}
rr_demo_off() { rr_adb shell am broadcast -a com.android.systemui.demo -e command exit >/dev/null; }

rr_kill() { rr_adb emu kill; }
