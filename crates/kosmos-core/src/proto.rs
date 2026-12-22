// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! What a front end may ask of the root service `kosmosd`. One JSON
//! object per line in both directions over a Unix socket. There is no
//! request that carries a command or a free path to write to.

use orbit_i18n::tr;
use serde::{Deserialize, Serialize};

use crate::check::Problem;
use crate::disks::Disk;
use crate::plan::{Keyboard, Plan, Secrets};

pub const PROTOCOL: u32 = 1;
pub const SOCKET: &str = "/run/kosmos/kosmosd.sock";
/// Longest line either side accepts.
pub const MAX_LINE: usize = 1 << 20;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", tag = "do", deny_unknown_fields)]
pub enum Request {
    Hello {
        protocol: u32,
    },
    /// Disks, firmware, memory, network. Reads only.
    Machine,
    /// Apply a keyboard layout to the console of the installer.
    Keyboard {
        keyboard: Keyboard,
    },
    WifiScan,
    WifiConnect {
        ssid: String,
        password: String,
    },
    /// Check a plan. The answer carries the nonce [`Request::Install`] needs.
    Review {
        plan: Plan,
    },
    /// Start. Refused unless nonce and fingerprint belong to the last
    /// review and the disks did not change since.
    Install {
        plan: Plan,
        secrets: Secrets,
        nonce: String,
        fingerprint: String,
    },
    /// State of the installation and the log lines from `from` on.
    Status {
        from: u64,
    },
    /// Takes effect between two steps.
    Cancel,
    Reboot,
    PowerOff,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", tag = "is")]
pub enum Response {
    Hello { protocol: u32, version: String },
    Machine { machine: Box<Machine> },
    Wifi { networks: Vec<WifiNetwork> },
    Review(Review),
    Status(Status),
    Done,
    Error { code: ErrorCode, detail: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ErrorCode {
    Unreachable,
    Protocol,
    /// The plan is not the one that was reviewed, or a disk changed.
    Stale,
    Invalid,
    Busy,
    WifiFailed,
    Failed,
}

impl ErrorCode {
    pub fn text(self) -> &'static str {
        match self {
            Self::Unreachable => tr("Der Installationsdienst antwortet nicht."),
            Self::Protocol => tr("Oberfläche und Installationsdienst passen nicht zusammen."),
            Self::Stale => tr("An den Laufwerken hat sich etwas geändert. Bitte die Zusammenfassung noch einmal prüfen."),
            Self::Invalid => tr("Die Angaben sind noch nicht vollständig."),
            Self::Busy => tr("Es läuft schon eine Installation."),
            Self::WifiFailed => tr("Die Verbindung hat nicht geklappt. Stimmt das Passwort?"),
            Self::Failed => tr("Das hat nicht geklappt."),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Machine {
    pub disks: Vec<Disk>,
    pub uefi: bool,
    pub secure_boot: bool,
    /// In bytes.
    pub memory: u64,
    /// `qemu`, `kvm`, `vmware`, … or empty on real hardware.
    pub virt: String,
    pub zfs: bool,
    pub online: bool,
    pub wifi: bool,
    pub interfaces: Vec<Interface>,
    /// Catalog entries whose packages are on the medium.
    pub bundled: Vec<String>,
    /// Installed size of a catalog entry in bytes, where known.
    pub sizes: Vec<(String, u64)>,
}

impl Machine {
    pub fn available(&self, id: &str) -> bool {
        self.bundled.iter().any(|b| b == id)
    }

    pub fn size_of(&self, id: &str) -> Option<u64> {
        self.sizes.iter().find(|(i, _)| i == id).map(|(_, s)| *s)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Interface {
    pub name: String,
    pub wireless: bool,
    pub connected: bool,
    pub address: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WifiNetwork {
    pub ssid: String,
    pub signal: u8,
    pub secured: bool,
    pub active: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Review {
    pub problems: Vec<Problem>,
    /// Empty when a problem stands in the way.
    pub nonce: String,
    pub fingerprint: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Phase {
    #[default]
    Idle,
    Running,
    Cancelled,
    Failed,
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Step {
    Preflight,
    Partition,
    Format,
    Base,
    Packages,
    Configure,
    Account,
    Boot,
    Verify,
    Finish,
}

impl Step {
    pub const ALL: [Step; 10] = [
        Self::Preflight,
        Self::Partition,
        Self::Format,
        Self::Base,
        Self::Packages,
        Self::Configure,
        Self::Account,
        Self::Boot,
        Self::Verify,
        Self::Finish,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Preflight => tr("Medium und Laufwerke prüfen"),
            Self::Partition => tr("Partitionen anlegen"),
            Self::Format => tr("Dateisysteme anlegen"),
            Self::Base => tr("Grundsystem kopieren"),
            Self::Packages => tr("Programme installieren"),
            Self::Configure => tr("System einrichten"),
            Self::Account => tr("Benutzer anlegen"),
            Self::Boot => tr("Startmenü einrichten"),
            Self::Verify => tr("Ergebnis prüfen"),
            Self::Finish => tr("Aufräumen"),
        }
    }

    /// Share of the whole, from measured installations.
    pub fn weight(self) -> f64 {
        match self {
            Self::Preflight => 6.0,
            Self::Partition => 1.0,
            Self::Format => 2.0,
            Self::Base => 18.0,
            Self::Packages => 52.0,
            Self::Configure => 3.0,
            Self::Account => 1.0,
            Self::Boot => 14.0,
            Self::Verify => 1.0,
            Self::Finish => 2.0,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Status {
    pub phase: Phase,
    pub step: Option<Step>,
    /// Progress of the current step, where it can be measured.
    pub part: Option<f64>,
    /// What is being worked on, e.g. a package name.
    pub detail: String,
    /// Whether the disks have been written to.
    pub mutated: bool,
    pub error: Option<Failure>,
    /// Things that did not work out but did not stop the installation.
    /// German key texts, translated by the front end.
    #[serde(default)]
    pub notes: Vec<String>,
    pub log: Vec<String>,
    /// Pass this as `from` next time.
    pub next: u64,
}

impl Status {
    /// 0 to 1 over all steps.
    pub fn overall(&self) -> f64 {
        if self.phase == Phase::Done {
            return 1.0;
        }
        let Some(step) = self.step else { return 0.0 };
        let total: f64 = Step::ALL.iter().map(|s| s.weight()).sum();
        let before: f64 = Step::ALL
            .iter()
            .take_while(|s| **s != step)
            .map(|s| s.weight())
            .sum();
        (before + step.weight() * self.part.unwrap_or(0.0).clamp(0.0, 1.0)) / total
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Failure {
    pub step: Step,
    /// Stable, for searching: `partition.sfdisk`.
    pub code: String,
    /// Last words of the program that failed, without secrets.
    pub detail: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_only_grows() {
        let mut last = -1.0;
        for step in Step::ALL {
            for part in [None, Some(0.5), Some(1.0)] {
                let s = Status {
                    phase: Phase::Running,
                    step: Some(step),
                    part,
                    ..Status::default()
                };
                assert!(s.overall() >= last && s.overall() <= 1.0);
                last = s.overall();
            }
        }
    }

    #[test]
    fn unknown_requests_are_refused() {
        assert!(serde_json::from_str::<Request>(r#"{"do":"shell","cmd":"id"}"#).is_err());
        assert!(serde_json::from_str::<Request>(r#"{"do":"machine"}"#).is_ok());
    }
}
