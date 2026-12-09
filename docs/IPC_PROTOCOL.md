# Linux task IPC, version 1

One user-owned Unix stream socket in `$XDG_RUNTIME_DIR/nexus` (or an absolute `NEXUS_RUNTIME_DIR`). The parent must be owned by the current user and not writable by other identities; the runtime directory must be mode 0700 and the socket mode 0600. Both peers check Linux `SO_PEERCRED`. A file lock serializes daemon instances and stale socket replacement. Same-user processes are not isolated by this boundary.

Frames contain a 32-bit big-endian length (2–16,384), then a version byte, operation/status byte, and payload. Normal requests have a single response, with a two-second whole-frame read deadline. Unknown versions/operations, oversize lengths and malformed fields fail without executing code. Replies contain bounded UTF-8 status/metadata, not agent output. No TCP listener is involved.

| Op | Request | Reply |
|---:|---|---|
| 1–4 | Status, tasks, history, stop; empty payload | UTF-8 status or report; stop refuses while tasks are active |
| 5 | Create; printable task name | Owner handle `id:token` |
| 6 | Progress; owner handle, one space, integer 0–100 | Updated or error |
| 7 | Complete; owner handle | Updated or error |
| 8 | Track; printable task name | Display ID and an exclusive lease on the connection |
| 9 | PID; 4-byte big-endian unsigned integer | Lease message only |
| 10 | Finish; 4-byte big-endian exit status 0–255 | Recorded or error; lease ends |
| 11 | Watch; empty payload | Initial snapshot and updates until disconnect |
| 12 | Clear history; empty payload | Deletes saved completions, leaving active tasks alone |

An active connection may hold an idle lease or subscription. There are at most 24 total clients, eight managed leases, four subscriptions, and 64 remembered tasks. Once a lease frame begins, it uses the same read deadline. The PID is informational; the daemon never turns a received PID into a signal. The launcher executes the user's arguments directly and inherits the current terminal. A lost launcher connection marks the result unknown. Completed metadata is retained in a private SQLite file by default, with optional memory-only or disabled modes. History is bounded by retention age, row count and database size.

A watch snapshot contains the active count, LF, active rows (LF after each), an LF separator and recent rows (LF after each). Task names cannot contain controls, embedded newlines or designated bidirectional overrides. The subscription receives a replacement snapshot on task mutations rather than polling. Elapsed values describe the snapshot time. No opcode may create or resolve an agent approval.
