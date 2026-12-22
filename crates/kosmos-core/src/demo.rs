// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! A machine that does not exist, for `--demo`, screenshots and tests. It
//! never looks at real devices and changes nothing.

use std::time::{Duration, Instant};

use crate::catalog;
use crate::check;
use crate::client::Service;
use crate::disks::{Disk, Partition, GIB, MIB, TYPE_ESP};
use crate::proto::{
    ErrorCode, Interface, Machine, Phase, Request, Response, Review, Status, Step, WifiNetwork,
    PROTOCOL,
};

pub fn machine() -> Machine {
    let nvme = |n: u32, serial: &str| Disk {
        path: format!("/dev/nvme{n}n1"),
        model: "Samsung SSD 990 PRO 1TB".into(),
        serial: serial.into(),
        size: 1_000_204_886_016,
        transport: "nvme".into(),
        sector: 512,
        ..Disk::default()
    };
    let windows = Disk {
        path: "/dev/sda".into(),
        model: "WD Blue 2TB".into(),
        serial: "WD-1".into(),
        size: 2_000_398_934_016,
        transport: "sata".into(),
        rotational: true,
        sector: 512,
        table: "gpt".into(),
        partitions: vec![
            Partition {
                path: "/dev/sda1".into(),
                number: 1,
                start: MIB,
                size: 260 * MIB,
                fstype: "vfat".into(),
                partuuid: "p1".into(),
                parttype: TYPE_ESP.into(),
                ..Partition::default()
            },
            Partition {
                path: "/dev/sda2".into(),
                number: 2,
                start: 261 * MIB,
                size: 900 * GIB,
                fstype: "ntfs".into(),
                label: "Windows".into(),
                partuuid: "p2".into(),
                ..Partition::default()
            },
            Partition {
                path: "/dev/sda3".into(),
                number: 3,
                start: 261 * MIB + 900 * GIB,
                size: 400 * GIB,
                fstype: "ext4".into(),
                label: "Daten".into(),
                partuuid: "p3".into(),
                ..Partition::default()
            },
        ],
        ..Disk::default()
    };
    let stick = Disk {
        path: "/dev/sdb".into(),
        model: "Ultra USB 3.0".into(),
        serial: "U-1".into(),
        size: 31_000_000_000,
        transport: "usb".into(),
        removable: true,
        sector: 512,
        table: "gpt".into(),
        medium: true,
        busy: true,
        ..Disk::default()
    };
    Machine {
        disks: vec![nvme(0, "S-0"), nvme(1, "S-1"), windows, stick],
        uefi: true,
        secure_boot: false,
        memory: 32 * GIB,
        virt: String::new(),
        zfs: true,
        online: true,
        wifi: true,
        interfaces: vec![Interface {
            name: "enp5s0".into(),
            wireless: false,
            connected: true,
            address: "192.168.178.42/24".into(),
        }],
        bundled: catalog::ENTRIES.iter().map(|e| e.id.to_owned()).collect(),
        sizes: Vec::new(),
    }
}

/// How long the pretended installation takes.
const DURATION: Duration = Duration::from_secs(90);

#[derive(Default)]
pub struct Demo {
    started: Option<Instant>,
    cancelled: bool,
}

impl Demo {
    /// A line for every step that has begun.
    fn with_log(&self, from: u64) -> Status {
        let s = self.status();
        let begun = match s.phase {
            Phase::Done => Step::ALL.len(),
            _ => s
                .step
                .and_then(|at| Step::ALL.iter().position(|o| *o == at))
                .map_or(0, |i| i + 1),
        };
        let skip = usize::try_from(from).unwrap_or(0).min(begun);
        Status {
            log: Step::ALL[skip..begun]
                .iter()
                .map(|o| format!("== {}", o.title()))
                .collect(),
            next: begun as u64,
            ..s
        }
    }

    fn status(&self) -> Status {
        let Some(t) = self.started else {
            return Status::default();
        };
        if self.cancelled {
            return Status {
                phase: Phase::Cancelled,
                ..Status::default()
            };
        }
        let total: f64 = Step::ALL.iter().map(|s| s.weight()).sum();
        let mut at = t.elapsed().as_secs_f64() / DURATION.as_secs_f64() * total;
        for step in Step::ALL {
            if at < step.weight() {
                return Status {
                    phase: Phase::Running,
                    step: Some(step),
                    part: Some(at / step.weight()),
                    detail: if step == Step::Packages {
                        "orbit-shell".into()
                    } else {
                        String::new()
                    },
                    ..Status::default()
                };
            }
            at -= step.weight();
        }
        Status {
            phase: Phase::Done,
            ..Status::default()
        }
    }
}

impl Service for Demo {
    fn call(&mut self, request: &Request) -> Response {
        match request {
            Request::Hello { .. } => Response::Hello {
                protocol: PROTOCOL,
                version: env!("CARGO_PKG_VERSION").into(),
            },
            Request::Machine => Response::Machine {
                machine: Box::new(machine()),
            },
            Request::WifiScan => Response::Wifi {
                networks: vec![
                    WifiNetwork {
                        ssid: "FRITZ!Box 7590".into(),
                        signal: 82,
                        secured: true,
                        active: false,
                    },
                    WifiNetwork {
                        ssid: "Gast".into(),
                        signal: 41,
                        secured: false,
                        active: false,
                    },
                ],
            },
            Request::Review { plan } => {
                let problems = check::check(plan, &machine(), None);
                Response::Review(Review {
                    nonce: if check::blocks(&problems) {
                        String::new()
                    } else {
                        "demo".into()
                    },
                    problems,
                    fingerprint: plan.fingerprint(),
                })
            }
            Request::Install { nonce, .. } if nonce != "demo" => Response::Error {
                code: ErrorCode::Stale,
                detail: String::new(),
            },
            Request::Install { .. } => {
                self.started = Some(Instant::now());
                self.cancelled = false;
                Response::Done
            }
            Request::Status { from } => Response::Status(self.with_log(*from)),
            Request::Cancel => {
                self.cancelled = true;
                Response::Done
            }
            Request::Keyboard { .. }
            | Request::WifiConnect { .. }
            | Request::Reboot
            | Request::PowerOff => Response::Done,
        }
    }
}
