set shell := ["bash", "-euo", "pipefail", "-c"]
# JAVA_HOME, ANDROID_HOME, NDK_HOME for the Android recipes.
set dotenv-load

ndk_bin := env("NDK_HOME", "") / "toolchains/llvm/prebuilt/linux-x86_64/bin"
web := "pnpm --dir frontend"

# The one gate before a commit.
check: fmt-check clippy arch-check ipc-check max-lines record-ids test android-check bindings-check web-typecheck web-lint web-fmt-check web-test release-clean

# The gate on HEAD alone, in a reused worktree under target/: proves the last commit is green by itself.
check-head:
    scripts/check-head

# The desktop app against the dev server, as `com.webry.caldr.dev`: its own calendar, pairing and
# single instance, so it runs beside the installed caldr (`just install`).
dev:
    cargo tauri dev --config "{{ justfile_directory() }}/src-tauri/tauri.dev.conf.json"

# On the phone against the dev server, as `com.webry.caldr.dev` (the debug builds' `.dev` suffix in
# tauri.conf.json), beside the installed caldr.
android-dev:
    cargo tauri android dev

# caldr for everyday use: the desktop release in ~/.local/bin and the release APK on the phone adb
# reaches, as `com.webry.caldr` with the calendar and pairing it has; `desktop` or `phone` for one.
[positional-arguments]
install *what:
    scripts/install "$@"

apk:
    cargo tauri android build --apk --debug

logcat:
    "$ANDROID_HOME/platform-tools/adb" logcat -v color RustStdoutStderr:D Tauri:D '*:S'

fmt:
    cargo fmt --all
    {{ web }} format

fmt-check:
    cargo fmt --all --check

clippy:
    cargo clippy --workspace --all-targets --all-features -- -D warnings

test:
    cargo test --workspace

# Compiles the app, sync included, for an arm64 phone: catches desktop-only code before an APK
# build does.
android-check:
    CC_aarch64_linux_android="{{ ndk_bin }}/aarch64-linux-android24-clang" \
    AR_aarch64_linux_android="{{ ndk_bin }}/llvm-ar" \
    cargo check -p caldr-app --target aarch64-linux-android

# Layer boundaries. caldr-core's direct dependencies are an allowlist: adding one is a decision, not an accident.
arch-check:
    #!/usr/bin/env bash
    set -euo pipefail
    allowed='^(jiff|serde|specta|thiserror|uuid)$'
    direct=$(cargo tree -p caldr-core -e normal --depth 1 --prefix none | tail -n +2 | cut -d' ' -f1 | sort -u)
    if extra=$(grep -Ev "$allowed" <<<"$direct"); then
        echo "arch-check: caldr-core depends on" $extra "- only jiff, serde, specta, thiserror, uuid are allowed" >&2
        exit 1
    fi
    for crate in caldr-store caldr-sync caldr-backup; do
        deps=$(cargo tree -p "$crate" -e normal --prefix none | cut -d' ' -f1 | sort -u)
        if tauri=$(grep -E '^tauri' <<<"$deps"); then
            echo "arch-check: $crate must not depend on" $tauri >&2
            exit 1
        fi
    done

# Rust and TypeScript files within 600 lines, tests within 1000: split by concern before a file outgrows it.
max-lines:
    scripts/max-lines

# No decision record id in code or comments: the commit's `Decision:` trailer links it.
record-ids:
    scripts/record-ids

# The production frontend carries no dev-only code (the nav-timing log, `CALDR_DEV*`): a `vite build`, about a second.
release-clean:
    scripts/release-clean

# IPC rules no compiler sees. A sync Tauri command runs on the main thread, the UI thread on Android.
# `#[specta(type = ...)]` makes the generated schemas disagree with what serde sends.
ipc-check:
    #!/usr/bin/env bash
    if rg -U --pcre2 -n '#\[tauri::command(?![^\]]*async)[^\]]*\]\s*(?:#\[[^\]]*\]\s*)*(?:pub(?:\([^)]*\))?\s+)?fn\s' src-tauri/src; then
        echo "ipc-check: the commands above are sync; write them as async fn" >&2
        exit 1
    fi
    if rg -n '#\[specta\([^)]*\btype\s*=' crates src-tauri/src; then
        echo "ipc-check: specta type overrides above; send a type whose own Type matches its serde form" >&2
        exit 1
    fi

# Rewrites frontend/src/generated from the Rust types.
bindings:
    cargo run --quiet -p caldr-app --features bindings --bin export-bindings -- frontend/src/generated

bindings-check:
    out=$(mktemp -d) && trap 'rm -rf "$out"' EXIT && \
    cargo run --quiet -p caldr-app --features bindings --bin export-bindings -- "$out" && \
    diff -ru frontend/src/generated "$out"

web-typecheck:
    {{ web }} typecheck

web-lint:
    {{ web }} lint

web-fmt-check:
    {{ web }} format --check

web-test:
    {{ web }} test

# Foldkit's source at the installed version, for agents: frontend/repos/foldkit (gitignored), and
# Foldkit's own skills linked into .omp/skills. Run after installing or upgrading Foldkit.
foldkit-source:
    #!/usr/bin/env bash
    set -euo pipefail
    version=$(node -p "require('./frontend/node_modules/foldkit/package.json').version")
    rm -rf frontend/repos/foldkit
    git clone --quiet --depth 1 --branch "foldkit@$version" https://github.com/foldkit/foldkit.git frontend/repos/foldkit
    for skill in foldkit generate-program audit-program; do
        ln -sfn "../../frontend/repos/foldkit/skills/$skill" ".omp/skills/foldkit-$skill"
    done
    echo "foldkit $version: frontend/repos/foldkit, skills linked in .omp/skills/foldkit-*"

# Decision records: `just why` lists them; `just why layered-crates`; `just why src-tauri/src/commands.rs:20`.
why target="":
    scripts/decisions {{ if target == "" { "list" } else { "why " + target } }}

decision +title:
    scripts/decisions new {{ title }}

# A screenshot of the real app (debug build, 1200x800 virtual display) in any state: `just shot [--dark] <png>
# [scenario or data folder] [route] [steps or steps file]`, e.g. `just shot /tmp/a.png week /week/2026-11-23
# 'click 640 300; wait 300'`. Rebuilds only when a source changed. See scripts/shot and scripts/drive.
[positional-arguments]
shot *args:
    scripts/shot "$@"

# A calendar to look at in a data folder: empty, week, series, busy, import, reminder, reminder-later (see
# crates/store/examples/seed/main.rs). The folder must hold no calendar yet.
seed scenario data:
    cargo run --quiet -p caldr-store --example seed -- "{{ scenario }}" "{{ data }}"

# The `caldr` AVD (Android 17, x86_64) headless on emulator-5584, booted and set to a known state:
# English, 24-hour clock, Europe/Amsterdam, animations off, the status bar at 12:00. Running already,
# it only sets the state again. Never touches another emulator or a phone. See scripts/emulator.
emulator:
    scripts/emulator

emulator-stop:
    scripts/emulator stop

# `just shot` on the emulator (1080x2400): `just android-shot [--dark] <png> [scenario or data folder]
# [route] [steps or steps file]`, e.g. `just android-shot /tmp/a.png week / 'tap Day; tap Week'`.
# Starts the emulator, rebuilds the x86_64 debug APK only when a source changed and installs it fresh.
# See scripts/android-shot and scripts/android-drive.
[positional-arguments]
android-shot *args:
    scripts/android-shot "$@"

# The emulator's gate (minutes, so not in `check`): every steps file in scripts/android-tests, or the
# files given, each from a fresh install with its scenario seeded; one line per file, exits 1 on a failure.
[positional-arguments]
android-test *files:
    scripts/android-test "$@"

# A reminder fires with the window closed: the debug app hidden in a stand-in tray on a virtual display,
# a stand-in notification server logging what it receives; seeds an event, waits up to four minutes.
reminder-check:
    scripts/reminder-check

# Google export (or any .ics) into a scratch data folder, as the app imports it, without the app: prints what
# came in, what was not kept, and this week's occurrences to compare with Google. A data folder given is kept,
# so a second run shows a re-import adds nothing, and `just shot <png> <data folder>` shows it.
import-check file data="":
    cargo run --quiet -p caldr-store --example import_check -- "{{ file }}" "{{ data }}"

# Dev only: key press to painted grid in the debug app (dev frontend) on a virtual display, from the `busy` seed
# (or the data folder given); prints the app's `nav-timing` lines and a summary. A proxy: software rendering.
nav-timing data="" rounds="15":
    scripts/nav-timing "{{ data }}" "{{ rounds }}"

# `nav-timing` on the `caldr` emulator: the debug APK with a dev frontend, the `busy` seed, key presses through adb;
# prints the `nav-timing` lines, their summary and `dumpsys gfxinfo`'s frame statistics. A proxy: x86_64, SwiftShader.
android-nav-timing rounds="15":
    scripts/android-nav-timing "{{ rounds }}"

# Cold start of the release APK on the connected phone or emulator: TotalTime of `am start -W` per run, and the median.
startup-time runs="5":
    scripts/startup-time "{{ runs }}"

# Installs the debug APK and seeds the `reminder` scenario into it (the phone's calendar is copied off and put back).
# A reminder fires on the phone (USB) with caldr swiped away and the screen off, from an exact alarm; about three
# minutes. On the emulator too: `ANDROID_SERIAL=emulator-5584 just phone-reminder-check` when a phone is plugged in.
phone-reminder-check:
    scripts/phone-reminder-check

# On the `caldr` emulator: a reminder scheduled before `adb reboot` comes back as the same exact alarm and fires,
# with caldr not opened after the reboot; the emulator is set back to its known state. About six minutes.
emulator-reboot-check:
    scripts/emulator-reboot-check

# M5's done-when with two debug apps on this computer, each on its own virtual display and data folder: B
# pairs by typing A's code, an event made on A shows on B within 2 s, then edits on both sides with B
# off the network merge once it is back. PASS or FAIL with the numbers; screenshots in /tmp/caldr-overnight.
sync-check:
    scripts/sync-check

# Copies of the backups with two debug apps on this computer (own displays, data and documents
# folders): A makes the backups, B keeps copies; each new backup and one made while B was away land
# in B's folder byte for byte, and an event made during a 64 MiB copy shows on B within 2 s.
copies-check:
    scripts/copies-check

# The desktop debug app (virtual display, own data folder) and the `caldr` emulator, paired through the
# desktop's QR code handed to the emulator as scanned (the local network allowed): an event made on
# either shows on the other within 2 s, both measured. PASS or FAIL with the numbers.
sync-emulator-check:
    scripts/sync-emulator-check

# With caldr running here and the phone on USB: installs the debug APK (its data kept), copies the phone's
# calendar off, pairs if needed, and times an event saved on the phone until it is in this computer's calendar.
phone-sync-check:
    scripts/phone-sync-check

# On the Mac (`just check` cannot cover macOS from Linux): the release app bundle, then launch it.
mac-check:
    {{ web }} install --frozen-lockfile
    cargo tauri build --bundles app
    open target/release/bundle/macos/caldr.app

# An unattended orchestrator on one or more task files, done in the order given, following
# .omp/orchestrator.md; arguments from the first one starting with `-` go to omp.
overnight +args:
    scripts/overnight {{ args }}
