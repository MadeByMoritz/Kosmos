# Aufbau

| Teil | Aufgabe |
|---|---|
| `kosmos-core` | Plan, Prüfungen, Aufteilung der Laufwerke, Programme, Protokoll |
| `kosmosd` | Dienst mit Root-Rechten, führt den Plan aus |
| `kosmos-wizard` | Seiten und Ablauf, gemeinsam für beide Oberflächen |
| `kosmos-gui` | Grafische Oberfläche mit Orbit Kit |
| `kosmos-tui` | Textoberfläche |
| `kosmos-espsync` | `pinkstaros-esp-sync`, gleicht EFI-Systempartitionen ab |
| `iso/` | Bau des Mediums |
| `packaging/` | Pakete `kosmos` und `pinkstaros-base` |

## Trennung der Rechte

Die Oberflächen laufen ohne Root-Rechte als Benutzer `kosmos` und sprechen über `/run/kosmos/kosmosd.sock` mit dem Dienst. Der Dienst nimmt nur feste, typisierte Anfragen an und prüft, wer am anderen Ende sitzt.

Vor dem Löschen vergleicht er den bestätigten Plan und die Laufwerke noch einmal. Hat sich seit der Zusammenfassung etwas geändert, bricht er ab. Programme startet er mit fester Argumentliste, nie über eine Shell. Passwörter gehen nur über die Standardeingabe und stehen nicht im Protokoll.

## Ablauf einer Installation

1. Laufwerke aufteilen, formatieren und einhängen
2. Grundsystem vom Medium auspacken
3. Pakete aus der Paketquelle auf dem Medium installieren
4. System einrichten, Konto anlegen
5. initramfs und GRUB
6. Aushängen, Pools exportieren

Das Protokoll liegt währenddessen in `/run/kosmos/install.log` und danach im neuen System unter `/var/log/kosmos/`.

## Medium

Das laufende System besteht aus zwei Schichten. `live/base.squashfs` ist zugleich das Grundsystem für die Installation, `live/live.squashfs` enthält nur, was der Installer zusätzlich braucht.
