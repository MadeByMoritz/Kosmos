# Kosmos repository instructions

## Project status and scope

- `PLAN.md` is a proposal, not a feature list for an existing installer.
- This repository has no implemented installer, disk backend or ISO pipeline.
- Do not add product code, build scripts, package metadata or a license as part
  of documentation preparation.

## Before changing anything

- Read this file, `README.MD`, `PLAN.md`, the PinkStarOS project plan and the
  target disk/image state. Preserve existing user changes.
- Keep each project decision labeled as planned, optional, implemented and
  verified, or still open. Never mark acceptance boxes without evidence.
- Use only isolated QEMU images for write-path tests. Do not operate on a real
  disk or restart a production service without explicit authorization.

## Safety and integration

- Debian 13 Trixie/amd64 is the initial target. Preserve APT and dpkg; do not
  create a package format, resolver, partitioner or bootloader.
- A future UI must not form shell commands or receive a generic root-command
  endpoint. Validate and re-identify every device immediately before writes.
- Destructive actions need a target-specific preview and explicit confirmation.
  Never promise rollback without an end-to-end tested mechanism.
- Orbit, Orbit Kit and Styleguide-for-all are read-only references:
  [Orbit](https://github.com/MadeByMoritz/orbit),
  [Orbit Kit](https://github.com/MadeByMoritz/orbit/tree/main/crates/orbit-kit),
  [Styleguide-for-all](https://github.com/MadeByMoritz/Styleguide-for-all).
  Orbit Kit exists as a private-to-the-workspace path crate with
  `publish = false`; check availability, compatibility and license terms before
  proposing it as a dependency. The Styleguide repository is private; never
  push, edit, or open a PR there without prior explicit approval.
- Never commit passwords, recovery keys, tokens, private host details, user
  disk identifiers or unredacted diagnostic logs.

## Documentation and verification

- Keep German/English, keyboard-only, screen-reader, contrast, scaling and
  small-window access in scope.
- Reference established tools accurately; proposals are not implemented
  dependencies. Record unresolved security and packaging decisions.
- Before review, check links, Markdown, `git diff --check`, and that no
  unplanned files, product code or license were introduced.
