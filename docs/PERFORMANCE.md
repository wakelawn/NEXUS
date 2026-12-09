# Preview verification

## Checks and environment

- Rust 1.100.1, installed under the project without running a downloaded installer script. The Cargo workspace has no registry dependencies; the native binary links against system GTK 3, GLib, Cairo and SQLite.
- Ubuntu 26.04.1 LTS on GNOME Wayland. The Wayland review window negotiated a normal XDG toplevel and attached a buffer. XWayland offered compositing and one monitor at 2× scaling; a native Xorg session and additional monitors were not available.
- On XWayland the Rust capsule measured 188 × 44 logical pixels at idle, expanded to 430 logical pixels with keyboard activation, and contracted again. The server reported a 32-bit visual and both the topmost and skip-taskbar hints.
- One preview build was observed mapped after 516 ms in a warm desktop session. The settled UI used 34,872 KiB RSS after an expand/contract cycle. During a four-second idle sample no CPU ticks accrued (100 Hz counter). These are single host observations, not a cold-start or sustained performance benchmark.
- The live XWayland window expanded from 188 to 300 logical pixels on task registration, and to 468 on opening the dashboard. The task completed and appeared in SQLite history. A network-system-call trace of that daemon found no internet or packet sockets.
- Offline Rustfmt, Clippy with warnings denied, release build, 11 unit tests, and the malformed-IPC integration test passed. The task-engine smoke test passed, including owner-handle checks, storage permissions, restart persistence, and clearing history.
- The Linux amd64 Debian and portable preview packages were extracted into an isolated project directory. The packaged binaries reported the expected version and both archive hashes verified. Repeating packaging from the same binary produced identical checksums. The stripped binary was 568,456 bytes.
- The mock policy-block card was visually checked on XWayland: exact arguments, target, scope, sandbox and risk were visible, and both decision buttons were disabled. An expiry fixture also transitioned to the lock state.
- Preview 2 selected the XWayland dock automatically from the default GNOME Wayland session. Its top matched the compositor's work-area edge at y=64 physical pixels on a 2× display. Sampled widths progressed from 188 through 263, 396 and 425 to 430 logical pixels, then returned to 188; the top edge did not move. The X11 input region included the centre and excluded a transparent corner. The forced Wayland companion still mapped and painted. Native layer-shell and KWin backdrop blur were not available on this host.
- The Windows amd64 simulator passed target-specific Clippy and linked as a native PE32+ GUI executable against Windows system libraries. The Win32 placement and DWM backdrop paths have not been run on a Windows desktop.
- The session sandbox blocks Unix credential and socket operations. Run the local IPC tests on an ordinary user session; no elevated account or root privileges are needed.
- `cargo audit` and `cargo deny check` remain pending if the corresponding utilities are not installed. This build's registry dependency graph is empty; that does not audit the installed native libraries.

## Performance targets

| Metric | Target | Remaining measurement |
|---|---:|---|
| Idle RAM | <50 MB; <30 MB preferred | Repeat after settling, including the daemon separately |
| Active RAM | <80 MB | Sample Run, Review and the live monitor |
| Idle CPU | <0.5% | CPU-time delta over a settled 60-second window |
| Cold startup | <1 s | Fresh launch to first mapped and painted frame |
| Animation | 60 FPS on a 60 Hz display | Frame budget and dropped frames during repeated transitions |
| Local IPC | <20 ms | Cold and warm round-trip distributions |
| Release binary | <20 MB preferred | Measure stripped binary and report system dependencies separately |
| Idle disk / network | Near zero / zero NEXUS internet calls | Trace own processes, distinguishing desktop and local IPC |

Repeat on a native Xorg session and multi-monitor setup. Compare GTK with a GPU-backed native renderer using the same workloads before choosing a final production backend.
