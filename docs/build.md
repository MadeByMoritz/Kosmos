# ISO bauen und testen

## Bauen

Der Bau läuft in einer virtuellen Maschine mit Debian 13. Auf dem eigenen Rechner sind keine Root-Rechte nötig, nur KVM, QEMU, Rust und etwa 30 GB Platz. Einmalig das Abbild `debian-13-nocloud-amd64.qcow2` von [cloud.debian.org](https://cloud.debian.org/images/cloud/trixie/latest/) laden.

```sh
cargo build --release
python3 iso/builder.py up debian-13-nocloud-amd64.qcow2
python3 iso/builder.py build
python3 iso/builder.py down
```

Die ISO liegt danach mit Prüfsumme in `dist/`. Sie heißt `PinkStarOS-<Version>-amd64.iso`; die Version von PinkStarOS steht in `manifests/release` und wird mit jedem Release angehoben, auch wenn Kosmos selbst unverändert bleibt. Fertige Schritte werden beim nächsten Mal übersprungen. `ZSTD=3` packt schneller und größer, gut für Tests.

Daneben entsteht `PinkStarOS-<Version>-live-amd64.iso`: derselbe Inhalt und dazu `live/desktop.squashfs`, der Desktop zum Ausprobieren ohne Installation (Stufe `try` von `iso/build.sh`). Das ist, was Kosmos bei unveränderter Vorauswahl installiert (`kosmosd --live` nennt die Pakete), als Schicht über dem Grundsystem, mit einem Benutzer `pinkstar` (Passwort `pinkstar`, `sudo` ohne Passwort), der sofort angemeldet ist, und mit den Dateien unter `iso/try/`. Das Startmenü des Mediums bietet das Ausprobieren nur an, wenn die Schicht auf dem Medium liegt; gestartet wird sie mit `module=desktop` statt der Schicht des Installers. Zwei Abbilder, weil eine Datei in einem Release höchstens 2 GiB haben darf und die Schicht neben den Paketen nicht hineinpasst.

### Versionen

`manifests/release` nennt die Version von PinkStarOS. `manifests/components.tsv` legt die Pakete von PinkStarOS mit Version und Prüfsumme fest. `manifests/*.list` nennt die Debian-Pakete.

## Testen

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
python3 tests/install_test.py dist/PinkStarOS-1.1.0-amd64.iso
```

Das letzte installiert in virtuellen Maschinen, startet das Ergebnis von den eigenen Laufwerken und prüft es über SSH. Einzelne Fälle gehen mit ihrem Namen, etwa `zfs-uefi zfs-bios`.

## Ohne Oberfläche installieren

`kosmosd` kann auf dem laufenden Medium auch einen fertigen Plan abarbeiten:

```sh
kosmosd --check plan.json
kosmosd --apply plan.json --secrets geheim.json --yes
```

Einen vollständigen Plan erzeugt `plan()` in `tests/install_test.py`. `kosmosd --machine` zeigt die erkannten Laufwerke, `kosmosd --catalog` die Programme.
