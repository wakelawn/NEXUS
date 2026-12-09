# NEXUS

NEXUS is a native Rust desktop island. On Linux it shows the tasks you launch or register through NEXUS, with local SQLite history. On Linux and Windows it also offers a separate simulator for task activity and permission reviews. It does not use a webview or require a cloud service.

**Current release candidate: 0.1.0 Preview 2.** Live task monitoring is Linux-only. Permission reviews are mock-only on both platforms; NEXUS does not approve or deny requests from real agents.

## Get started

| Platform | Release asset | Launch |
| --- | --- | --- |
| Linux amd64 | `nexus_0.1.0-preview2_linux-amd64.tar.gz` | Extract it and run `./portable/nexus monitor`. No installer or administrator privileges required. |
| Ubuntu/Debian amd64 | `nexus_0.1.0~preview2_amd64.deb` | Install with your package manager, then open NEXUS from the app menu or run `nexus monitor`. |
| Windows amd64 | `nexus_0.1.0-preview2_windows-amd64.exe` | Open the standalone simulator. This binary was cross-built; it has not been run on a Windows desktop. |

Download the asset and the accompanying `SHA256SUMS` from the same GitHub Release when it is published. On Linux, compare the file with `sha256sum FILE`; if you downloaded all assets, run `sha256sum -c SHA256SUMS`. On Windows, use `Get-FileHash .\nexus_0.1.0-preview2_windows-amd64.exe -Algorithm SHA256` and compare it to the listed hash.

Linux packages require glibc 2.39 or later and the GTK 3, GLib, Cairo, SQLite, and X11 runtime libraries. Preview 2 was tested on Ubuntu 26.04 LTS with GNOME Wayland and XWayland. The Windows simulator targets Windows 10 or 11; Windows 11 Desktop Acrylic is optional.

## Live tasks on Linux

Run `nexus monitor`, then launch or register a task explicitly from another terminal. If you use the portable archive, replace `nexus` with the path to the extracted binary.

```sh
nexus run -- cargo build --release
nexus tasks
nexus history
```

To track a job started outside NEXUS, register it manually and use its returned owner handle for updates:

```sh
handle=$(nexus task create --name 'Building Backend')
nexus task update "$handle" --progress 50
nexus task complete "$handle"
```

The daemon starts on demand, or explicitly with `nexus start`. Use `nexus status` to check it and `nexus stop` to stop it after active tasks finish. Progress is reported by the job owner; NEXUS never invents a completion percentage.

`nexus run` launches the supplied executable and arguments in the foreground without shell expansion or an extra sandbox. `nexus agent codex`, `nexus agent claude`, and `nexus agent gemini` are foreground launcher shortcuts for installed executables on PATH. They leave agent-native approvals and sandbox settings alone.

## Island and simulator

The island attaches to the top centre of the monitor's usable area, below any reserved system panel. Click it to expand the dashboard. Choose a monitor with `--monitor INDEX`, add a gap with `--offset PX`, or turn off motion with `--reduced-motion`.

On Linux, NEXUS uses Wayland layer-shell where supported by the compositor and optional GTK layer-shell library. On GNOME it can use the session's local composited XWayland display for docking. If neither is available, it opens a companion window. Use `--companion` to request that fallback or `GDK_BACKEND=wayland` to keep GTK on Wayland. No shell extension or system configuration change is required. KWin can provide backdrop blur on X11; otherwise NEXUS paints a translucent tint and soft shadow without capturing the desktop.

Open the simulator with `nexus` (without `monitor`) or use a fixture directly:

```sh
nexus --scenario run
nexus --scenario review
nexus --scenario expire --reduced-motion
```

The simulator shows the original arguments, working directory, target, scope, and risk rationale. Its decisions never run commands or change permissions.

## Privacy and limitations

- The Linux daemon uses a private local Unix socket. It records display names and task state, not agent prompts, command arguments, environment values, or terminal output.
- Completed task names, elapsed times, and exit status are saved by default under `$XDG_STATE_HOME/nexus` (usually `~/.local/state/nexus`). The default limit is 64 completions and a 30-day retention window. Older entries are hidden from history and deleted at daemon startup or after a later completion; they are not removed by an idle timer.
- Before starting the daemon, set `NEXUS_HISTORY=off` to disable new history, `NEXUS_HISTORY=memory` to keep it only until shutdown, `NEXUS_HISTORY_DAYS` to choose 1–365 days, or `NEXUS_STATE_DIR` to choose a different absolute state directory. `nexus history --clear` deletes existing saved completions without changing active tasks. Do not put credentials in task names.
- Windows currently has no live task IPC or history and its custom controls do not yet expose individual Windows UI Automation controls. Linux has known accessible-label and potential backdrop-contrast issues. See the [Preview 2 audit](docs/AUDIT_PREVIEW2.md).
- Real agent approval adapters, process-tree cancellation, full desktop settings, Fedora RPM, and Windows task monitoring are not included.

## Build and verify

The workspace pins Rust 1.100.1 and has no Cargo registry dependencies. Install the pinned toolchain, a native linker, and the Linux runtime libraries listed above before building. Cargo can build the project offline once the toolchain is available.

```sh
cargo build --release --offline --locked
./target/release/nexus monitor
```

```sh
cargo fmt --all -- --check
cargo clippy --offline --locked --workspace --all-targets -- -D warnings
cargo test --offline --locked --workspace
sh tests/task-engine.sh
```

The daemon integration tests need a normal unprivileged Linux session with Unix socket peer credential checks. See the [verification record](docs/PERFORMANCE.md) for checks run, platform limits, and pending audit tools.

## Project and release information

- [Changelog and release notes](CHANGELOG.md)
- [Git and GitHub release checklist](docs/RELEASING.md)
- [Architecture](docs/ARCHITECTURE.md), [IPC protocol](docs/IPC_PROTOCOL.md), and [agent integration notes](docs/AGENT_INTEGRATION.md)
- [Security reporting](SECURITY.md) and [threat model](docs/THREAT_MODEL.md)
- [MIT license](LICENSE)
