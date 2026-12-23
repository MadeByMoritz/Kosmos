<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/img/logo-dark.png">
    <img src="docs/img/logo-light.png" width="420" alt="PinkStar Operating System">
  </picture>
</p>

# Kosmos

Kosmos installiert [PinkStarOS](https://github.com/MadeByMoritz/PinkStarOS) auf einem Rechner: grafisch mit Orbit Kit oder als Textoberfläche im Terminal. Grundlage ist Debian 13 (amd64). Die ISO enthält alle Pakete, eine Internetverbindung ist nicht nötig.

![Startseite des Installers](docs/img/willkommen.png)

## Was Kosmos kann

- **Desktop oder Server.** Der Desktop ist Orbit. Der Server ist ein kleines System ohne Oberfläche.
- **ZFS** auf einem Laufwerk oder als Spiegel (RAID 1), RAID 10, RAIDZ1 und RAIDZ2. Jedes Laufwerk eines Spiegels startet allein. Mehr dazu in [ZFS](docs/zfs.md).
- **ext4 und Btrfs**, auf Wunsch verschlüsselt (LUKS2, bei ZFS die eigene Verschlüsselung).
- **Ganzes Laufwerk, freier Platz neben einem anderen System oder eigene Partitionen.**
- **UEFI und BIOS.** Secure Boot geht mit ext4 und Btrfs, nicht mit ZFS.
- **Programme zur Auswahl:** Firefox, Chromium, LibreOffice, Thunderbird, VLC, GIMP, Drucken, MoritzEdit Neo, Docker und Werkzeuge.
- **Dienste zur Auswahl:** SSH-Server mit Passwort oder Schlüssel, automatische Sicherheitsupdates.
- **Deutsch und Englisch.**

Bis zur Bestätigung in der Zusammenfassung wird nichts verändert.

## Voraussetzungen

| | Server | Desktop |
|---|---|---|
| Prozessor | 64 Bit (amd64) | 64 Bit (amd64) |
| Platz für das System | 5 GB | 14 GB |
| Arbeitsspeicher | 2 GB | 4 GB |

## Installieren

Die fertige ISO steht im [Release von PinkStarOS](https://github.com/MadeByMoritz/PinkStarOS/releases). Wie sie gebaut wird, steht in [ISO bauen und testen](docs/build.md). Getestet ist Kosmos bisher in virtuellen Maschinen, noch nicht auf echter Hardware.

1. ISO auf einen USB-Stick schreiben. **Alles auf dem Stick wird gelöscht**, `/dev/sdX` ist der Stick:

   ```sh
   sudo dd if=PinkStarOS-1.1.0-amd64.iso of=/dev/sdX bs=4M conv=fsync status=progress
   ```

2. Vom Stick starten und im Menü die grafische oder die Textversion wählen.
3. Den Seiten folgen. Beim Neustart den Stick abziehen.

Es gibt zwei Abbilder. `PinkStarOS-<Version>-amd64.iso` installiert. `PinkStarOS-<Version>-live-amd64.iso` kann dasselbe und bietet im Startmenü zusätzlich **PinkStarOS ausprobieren, ohne zu installieren**: der fertige Desktop mit den Programmen der Vorauswahl, im Arbeitsspeicher, ohne den Rechner zu verändern (mindestens 4 GB Arbeitsspeicher). Von dort startet „PinkStarOS installieren“ im Startmenü denselben Installer. Das zweite Abbild ist rund 3 GB groß und liegt im Release in zwei Teilen, weil eine Datei dort höchstens 2 GiB haben darf; zusammengefügt wird es mit `cat PinkStarOS-<Version>-live-amd64.iso.part1 PinkStarOS-<Version>-live-amd64.iso.part2 > PinkStarOS-<Version>-live-amd64.iso`.

Unter **Mehr** im Startmenü stehen ein einfacher Grafikmodus und die Installation über die serielle Konsole. Startet die grafische Version nicht, öffnet sich die Textversion.

## Ausprobieren ohne Installation

```sh
cargo run -p kosmos-gui -- --demo --window
cargo run -p kosmos-tui -- --demo
```

Die Vorschau arbeitet mit erfundenen Laufwerken und verändert nichts.

## Weiterlesen

- [ZFS: Aufbau und Laufwerk tauschen](docs/zfs.md)
- [ISO bauen und testen](docs/build.md)
- [Aufbau des Codes](docs/architecture.md)
- [Lizenzen anderer](THIRD-PARTY.md)
- [Ursprüngliche Spezifikation](docs/specification.md)

## Verhältnis zu Debian

PinkStarOS baut auf Debian auf, gehört aber nicht zum Debian-Projekt und wird von ihm weder unterstützt noch empfohlen. **Debian** ist eine eingetragene Marke von Software in the Public Interest, Inc.

Das Paket `pinkstaros-base` ersetzt den Namen in Systeminformationen, Begrüßung und Startmenü. Die Debian-Pakete selbst und ihre Lizenztexte bleiben unverändert, Updates kommen direkt von Debian.

## Lizenz

[Moritz Open License 1.0](LICENSE). Kosmos ist ein Projekt von [MadeByMoritz](https://github.com/MadeByMoritz), PinkStarOS das hauseigene System von [MoritzLabs](https://moritzlabs.de).
