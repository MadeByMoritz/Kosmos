# ZFS

## Aufbau

| Partition | Größe | Inhalt |
|---|---|---|
| 1 | 1 MB | GRUB für BIOS |
| 2 | 512 MB | EFI-Systempartition |
| 3 | 2 GB | Pool `pinkboot` mit `/boot` |
| 4 | Rest | Pool `pinkstar` mit dem System und `/home` |

Alle Laufwerke eines Verbunds sind gleich aufgeteilt. `pinkboot` ist getrennt, weil GRUB nur einen Teil der ZFS-Funktionen lesen kann, und liegt immer gespiegelt auf allen Laufwerken. Die EFI-Systempartitionen gleicht `pinkstaros-esp-sync` nach jeder Paketänderung ab. Gibt es die Namen der Pools schon, heißen die neuen `pinkboot2` und `pinkstar2`.

ZFS nimmt sich höchstens ein Viertel des Arbeitsspeichers als Zwischenspeicher. Der Wert steht in `/etc/modprobe.d/zfs.conf`.

Secure Boot muss mit ZFS ausgeschaltet sein, da Debian das Kernelmodul nicht signiert.

## Zustand prüfen

```sh
zpool status
```

`ONLINE` heißt, alles ist da. Bei `DEGRADED` fehlt ein Laufwerk, das System läuft aber weiter.

## Defektes Laufwerk im Spiegel tauschen

Rechner ausschalten, Laufwerk wechseln, wieder starten. Das System startet vom verbliebenen Laufwerk. Alle folgenden Befehle brauchen eine Root-Shell (`sudo -i`).

**1. Laufwerke bestimmen.** `old` ist das verbliebene, `new` das neue, leere Laufwerk. Bei NVMe heißen Partitionen `/dev/nvme0n1p2` statt `/dev/sda2`, dann `s=p` setzen.

```sh
lsblk -o NAME,SIZE,MODEL,SERIAL
old=/dev/sda new=/dev/sdb s=
```

**2. Aufteilung übernehmen.** Dabei wird alles auf `new` gelöscht.

```sh
sfdisk --dump $old | sed -E '/^(label-id|device|last-lba)/d; s/, uuid=[^,]*//' | sfdisk --wipe always $new
```

**3. In die Pools aufnehmen.** `zpool status` nennt das fehlende Laufwerk, meist als lange Zahl. In beiden Pools steht ein eigener Name. Für das neue am besten den Pfad aus `/dev/disk/by-id/` nehmen, er bleibt gleich.

```sh
ls -l /dev/disk/by-id/
zpool replace -f pinkboot NAME_IN_PINKBOOT /dev/disk/by-id/NEU-part3
zpool replace -f pinkstar NAME_IN_PINKSTAR /dev/disk/by-id/NEU-part4
zpool wait -t replace,resilver pinkstar
```

**4. Startfähig machen.**

```sh
mkfs.vfat -F 32 -n EFI $new${s}2
blkid -s UUID -o value $old${s}2 $new${s}2 >/etc/pinkstaros/esp.list
```

Mit UEFI:

```sh
pinkstaros-esp-sync --all
efibootmgr --create --disk $new --part 2 --label 'PinkStarOS (2)' --loader '\EFI\pinkstaros\grubx64.efi'
```

Mit BIOS:

```sh
ZPOOL_VDEV_NAME_PATH=1 grub-install $new
```

**5. Menü erneuern und prüfen.**

```sh
ZPOOL_VDEV_NAME_PATH=1 update-grub
zpool status
```

`tests/install_test.py` spielt diesen Tausch in einer virtuellen Maschine durch und startet danach nur vom neuen Laufwerk.
