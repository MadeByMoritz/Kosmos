# Kosmos project plan

## Status and scope

This document describes a proposal, not delivered functionality. The repository
was initialized with a placeholder README; the files in this change are
documentation only. **Implemented product features: none.** No installer,
backend, or ISO build is being claimed.

Kosmos is the PinkStarOS installer: an installer-only, offline-capable medium
for Debian 13 (Trixie), initially amd64. It must not silently become a general
live desktop. The aim is a comprehensible and recoverable installation that
does not modify a disk until the user has reviewed and confirmed the exact
target and operation.

## Requirements and feature status

**Planned requirements**

- Boot on UEFI and legacy BIOS where the selected Debian boot stack supports
  it; provide a usable text/TTY fallback when graphics fail.
- Offer language (German/English), keyboard test, locale, time zone, network
  setup, offline mode, accessibility options, and clear hardware diagnostics.
- Detect the installation medium and exclude it from targets. Show drives by
  model, capacity and transport; show serial numbers only when useful and never
  export them by default. Display SMART data only when available.
- Support a guided installation and, after separate safety review, a manual
  partitioning path. No implicit deletion, resizing or formatting.
- Present a final plan naming disks, partitions, formats, encryption, boot
  target, user, browser and network choices. Require explicit confirmation
  immediately before the first irreversible write.
- Plan GPT/EFI System Partition and BIOS boot partition as applicable; ext4 is
  the initial proposed default. Btrfs, swap file/partition and LUKS2 remain
  options only after tested support exists.
- Detect Windows, BitLocker and hibernated NTFS states. Do not offer risky
  resizing unless a tested flow and backup warning are available. Reuse an
  existing EFI System Partition without formatting only when explicitly
  selected.
- Create the initial user and hostname; explain administrator membership and
  optional autologin risks. Do not log, persist in plain text, or send passwords.
- Offer browser choices only when package availability, offline behavior and
  redistribution terms have been verified: Debian Chromium/Chromium, Firefox,
  Chrome, or Tor Browser. Do not add a store, office suite, or app catalog.
- Install a verifiable PinkStarOS root filesystem and configure `fstab`,
  `crypttab`, kernel/initramfs, GRUB, locale, network, package sources, user and
  greeter. Integrate Sputnik, Sanctuary and Daybreak only when their artifacts
  are released and compatible.
- Report the actual failed step, whether disks have already changed, available
  diagnostics, safe next actions and controlled unmount/cleanup. Do not promise
  rollback unless it has been demonstrated.

**Optional, gated features**

- Btrfs, LUKS2, swap partition, browser downloads, manual partitioning, dual
  boot and reuse of existing partitions.
- Dual boot and disk resizing are excluded from the first acceptance milestone
  until dedicated test images and recovery procedures pass.

**Already implemented**

- No installer or other product feature is implemented in this repository.
  Debian tools and Orbit Kit are references/candidates, not dependencies
  already integrated here.

## Proposed architecture and component boundaries

The following is a planning model; exact libraries, protocols and APIs remain
open.

| Component | Responsibility | Boundary |
|---|---|---|
| Installer UI | Navigation, input validation, preview, progress, accessibility and errors | Never runs arbitrary commands as root |
| Privileged backend | Validates allowed operations, target identity and order; performs only approved operations | Small, versioned interface; least privilege; no free-form command or shell API |
| Disk adapter | Calls established partition, crypto, filesystem, mount and boot tools | Re-checks device identity immediately before writes; rejects stale plans |
| Image/rootfs input | Supplies a pinned manifest of Debian base, architecture, package versions and hashes | Verify origin and hashes/signatures before installation |
| Integration adapters | Consume PinkPkg/Eclipse, Sputnik, Daybreak and Sanctuary artifacts | Optional, versioned and absent-safe; Debian APT/dpkg remain usable |

Possible established tools include libblockdev/parted, cryptsetup, mkfs,
mount, and GRUB. No tool or invocation contract is selected yet. User-provided
values must be passed as validated arguments, never interpolated into shell
strings. A backend must make stale-device and time-of-check/time-of-use
conditions explicit and fail closed.

## Dependencies and prerequisites

- PinkStarOS plan: Debian 13 `trixie`, amd64 first; Debian 14 migration is out
  of scope until a stable Debian 14 release and separate migration acceptance.
- A reproducible Debian rootfs, pinned package/snapshot manifest, verified
  package sources and an agreed signing/trust model.
- Documented boot/initramfs, Secure Boot and disk-layout decisions before
  writing production disk code.
- QEMU images and fake-device tests before any physical-device test.
- Orbit Kit is present in the public Orbit source tree, but is a local workspace
  crate marked `publish = false`; its API, license obligations and suitability
  have not been approved as a Kosmos dependency.
- No new product license is selected. Review all tool and asset licenses
  before packaging or redistribution.

## Security and privacy boundaries

- Treat disk selection, device paths, labels, filesystem metadata and manifests
  as untrusted and changeable. Bind confirmation to a revalidated target.
- Never format or repartition the boot medium, an unselected disk, or a target
  that changed identity after preview.
- Never accept arbitrary root commands from the UI; expose only typed,
  allow-listed operations with minimum privileges.
- Do not log passwords, recovery keys, private file names, full serial numbers,
  or network credentials. Redact exported logs and require the user's choice
  before exporting diagnostics.
- Do not use unsigned packages, unverified downloads, private GitHub tokens on
  the installed system, telemetry, mandatory account or cloud service.
- Do not disable Secure Boot or weaken encryption to enable branding.
- No real-disk or production-service testing without explicit authorization.

## Failure handling

Plan and test visible handling for: missing/unsupported disk, disk identity
change, full disk, damaged partition table, unsupported filesystem, unavailable
SMART, insufficient RAM/storage, missing firmware, offline install, failed
signature/hash, broken package, stale mirror, wrong password, LUKS failure,
interrupted writes, power loss, installer crash, failed mount/unmount, GRUB or
initramfs error, and failed reboot. The UI must state which operations
completed, which data may have changed, where redacted diagnostics can be
reviewed, and whether manual recovery is needed. Never display success after a
partial install.

## Accessibility and localization

German and English, keyboard-only navigation, focus indication, screen-reader
labels, high contrast, scalable text, small-window reflow, clear non-color-only
status and accessible error summaries are acceptance requirements. Keyboard
layout must be testable before credentials are entered. A text-mode route must
remain available if graphics or Orbit integration is unavailable.

## Inspiration and references

- [Debian Installer](https://www.debian.org/devel/debian-installer/) — established installation workflow and hardware support.
- [Calamares](https://calamares.io/) — modular installer concepts; no code or UI is assumed reusable.
- [Orbit](https://github.com/MadeByMoritz/orbit) and [Orbit Kit source](https://github.com/MadeByMoritz/orbit/tree/main/crates/orbit-kit) — read-only desktop integration reference.
- [Styleguide-for-all](https://github.com/MadeByMoritz/Styleguide-for-all) — read-only reference, private repository; no changes or PRs.

## Delivery phases

1. **Design gate:** threat model, disk state machine, backend contract, error
   taxonomy, source manifest and Secure Boot assumptions documented.
2. **Read-only prototype:** device discovery and install-plan preview using
   fake devices only; no write capability.
3. **Isolated MVP:** QEMU-only write path, offline rootfs, basic UEFI/BIOS
   install and text fallback.
4. **Integration:** encrypted/filesystem options and versioned interfaces to
   PinkPkg/Eclipse, Sputnik, Sanctuary and Daybreak, each independently gated.
5. **Release candidate:** reproducible ISO, signed inputs, security review,
   accessibility review, QEMU matrix and authorized real-hardware testing.

No phase beyond documentation has started in this repository.

## Open decisions

- UI toolkit and whether Orbit Kit is suitable; no dependency is approved.
- Privileged backend IPC and authorization mechanism.
- Supported hardware minimums and firmware delivery.
- Rootfs format, artifact manifest and offline update strategy.
- GPT/BIOS layout, default swap, Btrfs/LUKS availability and dual-boot scope.
- Browser packaging and redistribution rights.
- Secure Boot signing and recovery-key handoff.
- Whether installation logs may be exported and how redaction is presented.

## Acceptance criteria

- [ ] A fake-device preview cannot write to any block device.
- [ ] Confirmation identifies the exact target and every planned destructive operation; changed device identity cancels the plan.
- [ ] In QEMU, UEFI and BIOS installs complete from an empty image, boot to login, connect to a test network, run `apt update`, apply a signed test update and reboot.
- [ ] Offline install succeeds from verified local artifacts; unavailable or invalid artifacts stop with a specific error.
- [ ] LUKS, ext4, optional Btrfs, existing ESP and each supported dual-boot case have isolated images and documented results.
- [ ] Hashes of the installer medium and unselected disks remain unchanged in all disk-write tests.
- [ ] Interruptions, full disks, power loss and failed bootloader operations report actual partial state without claiming rollback.
- [ ] Keyboard-only, screen-reader, high-contrast, scaling, DE/EN and small-window checks pass.
- [ ] No credential or private path appears in normal or exported logs.
- [ ] License inventory, reproducible build record, artifact signatures and release manifest are reviewed before public stable release.
