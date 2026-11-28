# The emulator outlives the agent that started it

- Status: accepted
- Date: 2026-11-28
- Trace: omp session 01a2209f-049b-7074-9d95-5ff17fb2cec3

## Context

`just android-test` (23 files, about 12 minutes) lost the `caldr` emulator mid-run three times: adb
said `device offline`, then `device 'emulator-5584' not found`, and every later file failed. The
emulator's log ended in `Failed to find EmulatedEglContext/EmulatedEglImage` errors with no fatal line,
there was no crash report or core dump, and the host had memory to spare, so the host-side SwiftShader
looked guilty.

It was not. Each death came about seven minutes after the agent whose shell had started the emulator
finished. omp ends a finished agent's leftover processes: those whose environment holds the
`OMP_BASH_SESSION` its shell sets, sparing only those that ignore SIGHUP. `nohup` sets that, but QEMU
installs its own SIGHUP handler, so the emulator shut down cleanly (hence `offline` first) under the
next agent's run. Reproduced: an emulator started from a helper agent died on schedule during a run,
with a `setsid` start too; one started without the variable survived three full runs after the helper
was gone. The EGL errors also appear on runs that pass.

## Options

- **Change the graphics** (`-gpu guest`, `swangle`, `swiftshader_indirect`): aims at the wrong cause, and
  the existing record shows each mode without Minigbm breaks read-back; nothing to gain.
- **`setsid`**: a session and process group of its own. Tried: omp finds the processes by environment,
  not by group, so the emulator still died.
- **A clean environment (`env -i`)** or a `systemd-run --user` unit: also hide the variable, but drop
  whatever the emulator reads from the caller (`ANDROID_*`, `ANDROID_EMULATOR_FEATURES`, `TMPDIR`), or
  tie the scripts to systemd.
- **Start the emulator without `OMP_BASH_SESSION`** (`env -u`): one variable, named where it is dropped.
- **Restart and retry a file in `android-test`**: hides any death, this one included.

## Decision

`scripts/emulator` starts the emulator without `OMP_BASH_SESSION`. The emulator is shared by every
caller and is stopped only by `just emulator-stop`; the variable says the opposite. Dropping just that
variable fixes the cause and changes nothing else the emulator sees. The graphics stay as they are.

As a second layer, `android-test` starts the emulator again when it stopped during a file (that file
still fails, and the line says why), so one death costs one file rather than the rest of the run, and
`scripts/emulator` keeps the stopped emulator's log as `/tmp/caldr-emulator.log.previous`.

## Consequences

- An agent may start the emulator and finish; the next agent's run keeps it.
- If omp starts finding processes some other way, the deaths come back with the same signature; the
  `.previous` log and the restart line make that quick to see.
