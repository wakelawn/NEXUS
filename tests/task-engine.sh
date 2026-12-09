#!/bin/sh
# Linux smoke test; runs only harmless test commands under a private test runtime.
set -eu
case ${1:-target/release/nexus} in
  /*) nexus=${1:?} ;;
  *) nexus="$PWD/${1:-target/release/nexus}" ;;
esac
if [ ! -x "$nexus" ]; then
  printf '%s\n' "Build the release binary before running this smoke test." >&2
  exit 1
fi

mkdir -p .tooling
scratch=$(mktemp -d "$PWD/.tooling/task-test.XXXXXXXX")
export NEXUS_RUNTIME_DIR="$scratch/runtime"
export NEXUS_STATE_DIR="$scratch/state"
export NEXUS_HISTORY=disk

handle=
cleanup() {
  if [ -n "$handle" ]; then
    "$nexus" task complete "$handle" >/dev/null 2>&1 || :
  fi
  "$nexus" stop >/dev/null 2>&1 || :
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM

"$nexus" start
"$nexus" status | grep -q '0 active task'
[ "$(stat -c '%a' "$NEXUS_RUNTIME_DIR")" = 700 ]
[ "$(stat -c '%a' "$NEXUS_RUNTIME_DIR/daemon.sock")" = 600 ]

handle=$("$nexus" task create --name "Acceptance fixture")
"$nexus" task update "$handle" --progress 50
"$nexus" tasks | grep -F 'Acceptance fixture' | grep -q '50%'
if "$nexus" task update "$handle" --progress 101; then exit 1; fi
if "$nexus" task complete "${handle%%:*}:00000000000000000000000000000000"; then exit 1; fi
if "$nexus" stop; then exit 1; fi
"$nexus" task complete "$handle"
if "$nexus" task complete "$handle"; then exit 1; fi
handle=
"$nexus" history | grep -F 'Acceptance fixture' | grep -q 'exit=0'

"$nexus" run -- /bin/true
code=0
"$nexus" run -- /bin/sh -c 'exit 7' || code=$?
[ "$code" = 7 ]
"$nexus" history | grep '^sh  ' | grep -q 'exit=7'
"$nexus" stop
printf '%s\n' 'NEXUS local task engine smoke test passed'
