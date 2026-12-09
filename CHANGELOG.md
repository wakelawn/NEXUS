# Changelog

## 0.1.0 Preview 2

This is a development prerelease, not a stable or security-certified production release.

- Linux: native task island, live dashboard, foreground task wrapper, bounded local Unix socket IPC, and manually registered tasks with owner-scoped progress updates.
- Linux: private SQLite completion history with disk, memory-only, and disabled modes.
- Linux: top-centred docking on composited X11/XWayland, optional Wayland layer-shell, and a companion fallback. The capsule expands from the top edge with a spring transition; reduced motion is supported.
- Linux and Windows: local simulator for task activity, mock reviews, expiry, disconnects, malformed requests, and policy blocks. A simulated decision never runs a command.
- Windows amd64: portable Win32 simulator with monitor work-area placement, per-monitor DPI, and an optional Windows 11 Desktop Acrylic backdrop.
- Distribution: amd64 Debian package, Linux portable archive, standalone Windows executable, and SHA-256 checksums.

### Verification and known limitations

- The offline Linux build, formatting, Clippy, 14 Rust tests, task-engine smoke test, and package checksum checks passed. Docking and expansion were verified on GNOME Wayland through XWayland at 2× scaling. The native Wayland companion mapped and painted; native layer-shell and KWin blur were not tested.
- The Windows executable passed cross-target Clippy and linked as a native GUI binary, but it was not run on a Windows desktop. The Windows simulator has no live task monitoring or history.
- AT-SPI verified Linux dashboard activation and disabled controls on blocked mock requests. Dashboard/progress labels and Windows screen-reader support still need work. The [audit](docs/AUDIT_PREVIEW2.md) also records a modeled KWin contrast issue and the idle history retention gap.
- Real agent approvals, process-tree cancellation, full desktop settings, and Fedora RPM packaging are not included. `cargo audit` and `cargo deny` were not run. See the [verification record](docs/PERFORMANCE.md) for evidence and scope.
