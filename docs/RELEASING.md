# Preparing a GitHub release

## Source that goes in Git

Track the workspace and crate manifests, Rust source, `Cargo.lock`, `rust-toolchain.toml`, tests, packaging scripts, license, and documentation. Do not commit `target/`, `.tooling/`, `dist/`, the local runtime or history database, test traces, editor state, or credential files. Release binaries and checksums are GitHub Release attachments, not tracked source.

Review the candidate files before committing. If the folder does not yet have a repository, run `git init -b main` first. Then:

```sh
git status --short --untracked-files=all
git add -- .gitignore Cargo.toml Cargo.lock rust-toolchain.toml LICENSE \
  README.md CHANGELOG.md SECURITY.md crates docs packaging tests
git diff --cached --check
git diff --cached --stat
git ls-files -ci --exclude-standard
```

The last command should print nothing. Ignore rules do not untrack a file that was already committed. If an unexpected file appears in the staged list, unstage it and review it before committing. If credentials were previously committed, revoke them and review the history before publishing.

## Preview 2 assets

Use tag **`v0.1.0-preview.2`** and mark the GitHub release as a **pre-release**. Use the [Preview 2 changelog](../CHANGELOG.md) as the release body. Attach exactly these files from the local `dist/` directory:

| File | Scope |
| --- | --- |
| `nexus_0.1.0-preview2_linux-amd64.tar.gz` | Portable Linux monitor and simulator |
| `nexus_0.1.0~preview2_amd64.deb` | Debian-compatible Linux package |
| `nexus_0.1.0-preview2_windows-amd64.exe` | Cross-built Windows simulator only |
| `SHA256SUMS` | Hashes of the three assets above |

Before creating the release, run the checks in the [README](../README.md), read the [audit](AUDIT_PREVIEW2.md), and verify the exact files you plan to attach:

```sh
(cd dist && sha256sum -c SHA256SUMS)
```

For the Linux assets, build the binary and run:

```sh
cargo build --release --offline --locked
sh packaging/linux/build-preview.sh
```

The package script copies release documentation and regenerates the checksum manifest. If the matching Windows executable is already in `dist/`, the script includes it in the manifest. To recreate that executable, use a Rust toolchain with the `x86_64-pc-windows-gnu` target and an appropriate Windows GNU linker:

```sh
cargo build --release --offline --locked -p nexus-ui --target x86_64-pc-windows-gnu
mkdir -p dist
cp target/x86_64-pc-windows-gnu/release/nexus.exe dist/nexus_0.1.0-preview2_windows-amd64.exe
sh packaging/linux/build-preview.sh
```

Preview `.deb` metadata uses a local-only packaging contact by default. If publishing packages under a maintained identity, set `NEXUS_DEB_MAINTAINER` to your public release contact before packaging. The installer and portable archive are not signed; the checksum file checks integrity against the listed hashes, not publisher identity.

The release should not claim runtime Windows verification, a full accessibility audit, real agent approval mediation, or production readiness. Keep old Preview 1 assets out of the Preview 2 attachment list.
