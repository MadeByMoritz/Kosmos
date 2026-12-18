# Kosmos

Kosmos is the planned installer for PinkStarOS: an offline-capable installation
environment for Debian 13 (Trixie), initially amd64. The installation medium is
not a general-purpose live desktop.

**Status: planning only.** This repository currently contains documentation
preparation; no installer, disk-writing backend, or ISO build is implemented.
No product license has been selected.

- [Project plan, architecture, safety boundaries, and acceptance criteria](PLAN.md)
- [Repository-specific working instructions](AGENTS.md)
- [Orbit desktop](https://github.com/MadeByMoritz/orbit) — reference only
- [Orbit Kit source](https://github.com/MadeByMoritz/orbit/tree/main/crates/orbit-kit) — reference only; integration is undecided
- [Styleguide-for-all](https://github.com/MadeByMoritz/Styleguide-for-all) — read-only; currently private

The planned installer uses established Debian tooling rather than implementing
partitioning, encryption, package management, or a bootloader itself. Destructive
disk operations require a clear preview and an explicit confirmation.
