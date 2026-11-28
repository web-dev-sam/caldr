# The emulator runs memory-capped on ranchu buffers read back through host memory

- Status: accepted
- Date: 2026-11-28
- Trace: omp session 01a22209-9f48-757a-b7ff-b8535f1b6b7f
- Supersedes: 2026-11-27-the-emulator-harness-opens-routes-by-an-intent-ext

## Context

The kernel OOM-killed the `caldr` emulator's qemu at 50 GB of anonymous memory (and 11 GB in swap), 40
minutes into Android test runs, and the agents' harness went down with it. The guest has 4 GB.

The same loop on each configuration, qemu RSS in MB (100 screencaps / 10 starts of caldr / 5 installs):

| Configuration | Screencaps | Starts | Installs |
| --- | --- | --- | --- |
| `swiftshader`, Minigbm (emulator 37.3.10; 37.1.11 and 37.4.2 within 4 %) | +989 | +3120 | +1577 |
| `swiftshader_indirect`, Minigbm | +1003 | +3124 | +1567 |
| `guest` (falls back to `lavapipe`), Minigbm | +1017 | +1592 | +814 |
| `swiftshader`, ranchu, GLDirectMem and HasSharedSlotsHostMemoryAllocator | +16 | +200 | +136 |
| `lavapipe`, ranchu, the same two features | +28 | +120 | +175 |

With Minigbm, each screencap keeps a 1080x2400 buffer (10 MB) and each start some 300 MB, for good;
`android-drive` takes a screencap every 0.3 s until the screen holds still. gfxstream's source says why:
destroying a Minigbm buffer calls `closeColorBuffer`, which returns at once while RefCountPipe is on, as
the emulator has it; with RefCountPipe off, qemu crashes at boot. The image's own buffers (ranchu) abort
every CPU read on `!hasReadColorBufferDma`, as the superseded record found; the host offers that read
only when GLDirectMem (off by default) and HasSharedSlotsHostMemoryAllocator are both on. With them,
system_server and SurfaceFlinger kept their pids through every run.

Over longer runs, SwiftShader's own GLES (`swiftshader`) kept about 8 MB per test-like iteration: 4.8 to
6.5 GB in 34 minutes (`MALLOC_ARENA_MAX=2` changed nothing). ANGLE on SwiftShader's Vulkan (`lavapipe`)
levels off: a full `android-test` (23 of 23 passed) took it from 4.8 to 5.1 GB, then 84 iterations in 22
minutes to 5.2 GB.

## Options

- **Keep Minigbm and restart the emulator before a cap**: an 8 GB cap holds about eight test files; half a
  minute per restart, and the leak stays.
- **ranchu with the two features on `swiftshader`**: no buffer leak, but still growing.
- **ranchu with the two features on `lavapipe`**: flat after warming up.
- **A bound**: an address-space limit does not fit (a healthy qemu maps 95 GB it never touches); a
  watchdog is one more process to keep alive. A systemd user scope with `MemoryMax` and no swap is the
  kernel's own limit, and systemd keeps the reason (`oom-kill`) after the scope ends.

## Decision

ranchu with the two features on `lavapipe`: it removes the causes instead of bounding them, and keeps
gesture navigation. The cap anyway, 8 GB without swap (a healthy run peaked at 5.3 GB), so the next leak
stops the emulator instead of the computer. The scope runs the emulator in the caller's environment, so
dropping `OMP_BASH_SESSION` works as before; the scripts now need a systemd user manager. The superseded
record's route by an intent extra stands; only its graphics change.

## Consequences

- An emulator stopped at the cap says so on the next `scripts/emulator` ("stopped: memory cap") and in
  `android-test`'s restart line; its output is in `/tmp/caldr-emulator.log.previous`.
- An emulator started by hand with Minigbm leaks again; one without the two features restarts its
  framework on the first read back. Frame timings (`android-nav-timing`) are not comparable across the change.
- If a later image reads ranchu buffers back without the features, they can go.
