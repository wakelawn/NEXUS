# NEXUS architecture and milestones

1. **Native simulator:** `nexus-core` owns typed task and review state; `nexus-platform` owns Linux window capabilities; `nexus-ui` renders the island and hosts the simulator. GTK 3, Pango, and Cairo come from the system. No browser, network, subprocesses, or persistence. Mock decisions are in-memory only.
2. **Task engine:** Add a daemon, CLI, private local IPC, owned-child supervision, and bounded process output. Keep subprocess execution out of the UI and broker. Start with explicit launching, not terminal discovery.
3. **Permission broker:** Give the broker exclusive ownership of validated request/transport bindings and single-use decisions. Resolve or invalidate on timeout, disconnect, response, or crash. Persist minimal audit metadata through SQLite, never pending authorization. Use versioned bounded frames and peer verification; define deadline and connection budgets before enabling adapters.
4. **Codex:** Validate a pinned installed App Server schema and round-trip against its original stdio request. No privilege rewriting, profile weakening, or parallel execution of the reviewed command.
5. **Claude and Gemini:** Add structured monitoring first. Enable approval controls only after proving support for exact, one-shot native decisions with fail-closed behavior.
6. **Desktop integration:** Add settings, opt-in autostart, notifications and tray. The island uses layer-shell where available, a local composited XWayland window on GNOME Wayland for placement, and an ordinary companion when no supported dock is available. No GNOME settings or shell extensions are changed.
7. **Hardening:** Add adversarial IPC, process, crash and approval tests, dependency audit, and fuzzing before claiming release readiness.
8. **Performance:** Benchmark native GTK against a GPU-backed native prototype using the same workload; compare resident memory, startup, CPU, dropped frames, IPC latency and executable size before committing to a production backend.
9. **Windows:** Replace platform/window, transport, and process-supervision boundaries with native Windows implementations (Named Pipes, ACLs, DPI and Job Objects). Shared task and approval state stays platform-independent.
10. **Packaging:** Verify Ubuntu, Fedora and Windows packages, checksums and clean install/uninstall.

## Phase 1 acceptance

- Offline Cargo build, format, tests and lint; binary uses system GTK and no Rust registry dependencies.
- Idle, single/multiple running tasks, progress, success, error, fullscreen-independent companion, review and lock states are reachable without agents or API keys.
- Mock review shows exact arguments, paths, scope, reason and expected sandbox restrictions. Approve/deny consume the displayed request once; expired, disconnected, malformed and policy-blocked requests cannot be approved.
- On composited X11 or XWayland, the overlay is borderless, top-centred on the monitor work area, non-activating on map, and clips pointer input to the capsule. A layer-shell compositor can anchor it natively; the ordinary companion is the final fallback.
- Spring tests cover frame-rate independence, retargeting and settling. Idle rendering stops after transitions. Running tasks update elapsed time once per second and show an animated indicator unless reduced motion is enabled. Reduced motion skips animation.
- Record build and actual desktop observations separately from unverified targets. Do not declare RAM/FPS goals met without measurement.

## Current implementation status

The repository includes Phase 1 source and the initial Linux task engine: a foreground launcher, private user socket, in-memory active registry, private SQLite completion history, owner-bound manual updates, and event-driven native task monitoring. The isolated review state machine and structured risk classification are used only by the simulator. Real request transport, decision delivery, audit persistence, and stable cross-platform packaging remain pending. See [verification status](PERFORMANCE.md) for the distinction between runtime probes and Rust checks.
