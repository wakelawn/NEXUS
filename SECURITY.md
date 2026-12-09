# Security status

NEXUS is a development preview. The current release does not provide a sandbox for explicit `nexus run` commands or mediate a real agent's approvals. The local daemon stores minimal task metadata and cannot launch processes or issue approval decisions. Simulator approvals have no effect outside the mock scenario.

See the [Preview 2 audit](docs/AUDIT_PREVIEW2.md) for tested scope and known gaps, and the [threat model](docs/THREAT_MODEL.md) for trust boundaries.

## Reporting a vulnerability

Use GitHub's private vulnerability reporting if it is enabled on the repository. Otherwise, report privately to the maintainer through a verified project contact. Include the affected release, platform, impact, and enough information to identify the issue. Do not post live credentials, sensitive logs, or private task history in a public issue.
