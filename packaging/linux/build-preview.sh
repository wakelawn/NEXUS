#!/bin/sh
# Package an already-verified Linux release build. This does not install it.
set -eu
cd "$(dirname "$0")/../.."

if [ ! -x target/release/nexus ]; then
  printf '%s\n' 'Run cargo build --release --offline --locked first.' >&2
  exit 1
fi
if ! command -v dpkg-deb >/dev/null || ! command -v dpkg >/dev/null; then
  printf '%s\n' 'Debian packaging requires dpkg and dpkg-deb.' >&2
  exit 1
fi
version=$(target/release/nexus --version | cut -d ' ' -f 2)
dpkg --validate-version "$version"
revision=2
arch=$(dpkg --print-architecture)
maintainer=${NEXUS_DEB_MAINTAINER:-NEXUS preview packaging <nexus@localhost>}
if [ "$(printf '%s\n' "$maintainer" | wc -l)" -ne 1 ] ||
  printf '%s' "$maintainer" | LC_ALL=C grep -q '[[:cntrl:]]'; then
  printf '%s\n' 'NEXUS_DEB_MAINTAINER must be a single-line Debian maintainer contact.' >&2
  exit 1
fi
dist="$PWD/dist"
mkdir -p .tooling "$dist"
stage=$(mktemp -d "$PWD/.tooling/package.XXXXXXXX")
trap 'rm -rf -- "$stage"' EXIT
trap 'exit 1' HUP INT TERM
export SOURCE_DATE_EPOCH=${SOURCE_DATE_EPOCH:-0}

install -Dm755 target/release/nexus "$stage/portable/nexus"
install -Dm755 target/release/nexus "$stage/deb/usr/bin/nexus"
install -Dm644 packaging/linux/nexus.desktop "$stage/deb/usr/share/applications/nexus.desktop"
for document in README.md CHANGELOG.md SECURITY.md LICENSE docs/*.md; do
  install -Dm644 "$document" "$stage/portable/$document"
  install -Dm644 "$document" "$stage/deb/usr/share/doc/nexus/$document"
done
install -Dm644 LICENSE "$stage/deb/usr/share/doc/nexus/copyright"
mkdir -p "$stage/deb/DEBIAN"
cat > "$stage/deb/DEBIAN/control" <<CONTROL
Package: nexus
Version: $version~preview$revision
Section: devel
Priority: optional
Architecture: $arch
Maintainer: $maintainer
Depends: libc6 (>= 2.39), libgtk-3-0t64 | libgtk-3-0, libglib2.0-0t64 | libglib2.0-0, libcairo2, libsqlite3-0, libx11-6
Suggests: libgtk-layer-shell0
Description: Native Linux task island (development preview)
 Local task monitoring, SQLite history, and a mock permission simulator.
 Real agent approvals are not available in this preview.
CONTROL

deb="nexus_${version}~preview${revision}_${arch}.deb"
archive="nexus_${version}-preview${revision}_linux-${arch}.tar.gz"
windows="nexus_${version}-preview${revision}_windows-amd64.exe"
dpkg-deb --root-owner-group --build "$stage/deb" "$dist/$deb"
tar --sort=name --mtime="@$SOURCE_DATE_EPOCH" --owner=0 --group=0 --numeric-owner \
  -C "$stage" -cf "$stage/payload.tar" portable
gzip -n -c "$stage/payload.tar" > "$dist/$archive"
(
  cd "$dist"
  set -- "$deb" "$archive"
  if [ -f "$windows" ]; then
    set -- "$@" "$windows"
  fi
  sha256sum "$@" > SHA256SUMS
  sha256sum -c SHA256SUMS
)
