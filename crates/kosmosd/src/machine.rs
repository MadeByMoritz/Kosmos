// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! What this computer is and has. Everything here only reads, except for
//! joining a wireless network.

use std::fs;
use std::net::{TcpStream, ToSocketAddrs};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use kosmos_core::disks;
use kosmos_core::proto::{Interface, Machine, WifiNetwork};
use serde_json::Value;

use crate::run::{fault, At, Result, Run};
use crate::state::Shared;

pub const MEDIUM: &str = "/run/live/medium";

pub fn read(log: &Shared) -> Result<Machine> {
    let info: Value = fs::read(Path::new(MEDIUM).join("kosmos/medium.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let strings = |v: &Value| -> Vec<String> {
        v.as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|s| s.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    };
    let interfaces = interfaces(log);
    Ok(Machine {
        disks: disks::read().map_err(|e| fault("machine.lsblk", e))?,
        uefi: Path::new("/sys/firmware/efi").exists(),
        secure_boot: secure_boot(),
        memory: memory(&fs::read_to_string("/proc/meminfo").unwrap_or_default()),
        virt: Run::new(log, "machine.virt", "systemd-detect-virt")
            .arg("--vm")
            .read()
            .map(|s| s.trim().to_owned())
            .unwrap_or_default(),
        zfs: Run::new(log, "machine.zfs", "modinfo")
            .args(["-n", "zfs"])
            .quiet()
            .ok(),
        online: online(),
        wifi: interfaces.iter().any(|i| i.wireless),
        interfaces,
        bundled: strings(&info["bundled"]),
        sizes: info["sizes"]
            .as_object()
            .map(|o| {
                o.iter()
                    .filter_map(|(k, v)| Some((k.clone(), v.as_u64()?)))
                    .collect()
            })
            .unwrap_or_default(),
    })
}

fn secure_boot() -> bool {
    // Four bytes of attributes, then the value.
    fs::read("/sys/firmware/efi/efivars/SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c")
        .is_ok_and(|v| v.get(4) == Some(&1))
}

fn memory(meminfo: &str) -> u64 {
    meminfo
        .lines()
        .find_map(|l| l.strip_prefix("MemTotal:"))
        .and_then(|l| l.split_whitespace().next())
        .and_then(|n| n.parse::<u64>().ok())
        .unwrap_or(0)
        * 1024
}

/// One connection to the Debian mirror, with a short patience for DNS too.
fn online() -> bool {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let ok = ("deb.debian.org", 80).to_socket_addrs().is_ok_and(|mut a| {
            a.any(|a| TcpStream::connect_timeout(&a, Duration::from_millis(1500)).is_ok())
        });
        let _ = tx.send(ok);
    });
    rx.recv_timeout(Duration::from_secs(4)).unwrap_or(false)
}

fn interfaces(log: &Shared) -> Vec<Interface> {
    let json = Run::new(log, "machine.ip", "ip")
        .args(["-j", "address"])
        .read()
        .unwrap_or_default();
    parse_interfaces(&json, |name| {
        Path::new("/sys/class/net")
            .join(name)
            .join("wireless")
            .exists()
    })
}

fn parse_interfaces(json: &str, wireless: impl Fn(&str) -> bool) -> Vec<Interface> {
    let v: Value = serde_json::from_str(json).unwrap_or_default();
    v.as_array()
        .map(|a| {
            a.iter()
                .filter(|i| i["link_type"] == "ether")
                .filter_map(|i| {
                    let name = i["ifname"].as_str()?.to_owned();
                    let address = i["addr_info"]
                        .as_array()?
                        .iter()
                        .find(|a| a["scope"] == "global")
                        .map(|a| {
                            format!("{}/{}", a["local"].as_str().unwrap_or(""), a["prefixlen"])
                        })
                        .unwrap_or_default();
                    Some(Interface {
                        wireless: wireless(&name),
                        connected: !address.is_empty(),
                        address,
                        name,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn wifi_scan(log: &Shared) -> Result<Vec<WifiNetwork>> {
    let out = Run::new(log, "wifi.scan", "nmcli")
        .args([
            "-t",
            "-f",
            "ACTIVE,SIGNAL,SECURITY,SSID",
            "device",
            "wifi",
            "list",
            "--rescan",
            "yes",
        ])
        .limit(Duration::from_secs(30))
        .read()?;
    Ok(parse_wifi(&out))
}

/// `nmcli -t` escapes colons and backslashes with a backslash.
fn fields(line: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.last_mut().map(|s| s.extend(chars.next())).unwrap_or(()),
            ':' => out.push(String::new()),
            c => out.last_mut().map(|s| s.push(c)).unwrap_or(()),
        }
    }
    out
}

fn parse_wifi(text: &str) -> Vec<WifiNetwork> {
    let mut out: Vec<WifiNetwork> = Vec::new();
    for line in text.lines() {
        let f = fields(line);
        let [active, signal, security, ssid] = f.as_slice() else {
            continue;
        };
        if ssid.is_empty() {
            continue;
        }
        let n = WifiNetwork {
            ssid: ssid.clone(),
            signal: signal.parse().unwrap_or(0),
            secured: !(security.is_empty() || security == "--"),
            active: active == "yes",
        };
        // One entry per name, the strongest access point.
        match out.iter_mut().find(|o| o.ssid == n.ssid) {
            Some(o) => {
                o.active |= n.active;
                o.signal = o.signal.max(n.signal);
            }
            None => out.push(n),
        }
    }
    out.sort_by_key(|n| (!n.active, std::cmp::Reverse(n.signal)));
    out
}

/// The profile goes into a file only root may read, not onto a command
/// line. The installed desktop takes it over.
pub fn wifi_connect(log: &Shared, ssid: &str, password: &str) -> Result<()> {
    let text = wifi_profile(ssid, password).ok_or_else(|| fault("wifi.input", "invalid"))?;
    let dir = Path::new("/etc/NetworkManager/system-connections");
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .at("wifi.profile", dir)?;
    let path = dir.join("kosmos-wifi.nmconnection");
    let _ = fs::remove_file(&path);
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .at("wifi.profile", &path)?;
    std::io::Write::write_all(&mut f, text.as_bytes()).at("wifi.profile", &path)?;
    Run::new(log, "wifi.reload", "nmcli")
        .args(["connection", "reload"])
        .go()?;
    let up = Run::new(log, "wifi.up", "nmcli")
        .args(["--wait", "40", "connection", "up", "id", "kosmos-wifi"])
        .go();
    if up.is_err() {
        let _ = fs::remove_file(&path);
        let _ = Run::new(log, "wifi.reload", "nmcli")
            .args(["connection", "reload"])
            .go();
    }
    up
}

fn wifi_profile(ssid: &str, password: &str) -> Option<String> {
    if ssid.is_empty() || ssid.len() > 32 || password.chars().any(char::is_control) {
        return None;
    }
    // As a byte list a name needs no escaping.
    let bytes: String = ssid.bytes().map(|b| format!("{b};")).collect();
    let mut s = format!(
        "[connection]\nid=kosmos-wifi\ntype=wifi\nautoconnect=true\n\n[wifi]\nmode=infrastructure\nssid={bytes}\n\n"
    );
    if !password.is_empty() {
        if !(8..=64).contains(&password.len()) {
            return None;
        }
        // wpa-psk also covers WPA3 networks in transition mode.
        let secret = password.replace('\\', "\\\\");
        s.push_str(&format!(
            "[wifi-security]\nkey-mgmt=wpa-psk\npsk={secret}\n\n"
        ));
    }
    s.push_str("[ipv4]\nmethod=auto\n\n[ipv6]\nmethod=auto\n");
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_wifi_lists() {
        let n = parse_wifi("no:40:WPA2:Caf\\: eins\nyes:70:WPA2:Heim\nno:90:WPA2:Heim\nno:99::Offen\nno:10:WPA2:\n");
        let names: Vec<_> = n
            .iter()
            .map(|n| (n.ssid.as_str(), n.signal, n.secured, n.active))
            .collect();
        assert_eq!(
            names,
            [
                ("Heim", 90, true, true),
                ("Offen", 99, false, false),
                ("Caf: eins", 40, true, false)
            ]
        );
    }

    #[test]
    fn a_wifi_name_cannot_add_settings() {
        let p = wifi_profile("x\n[ipv4]", "12345678").unwrap_or_default();
        assert_eq!(p.matches("[ipv4]").count(), 1);
        assert!(wifi_profile("x", "1234567\n8").is_none() && wifi_profile("x", "kurz").is_none());
        assert!(!wifi_profile("x", "")
            .unwrap_or_default()
            .contains("wifi-security"));
    }

    #[test]
    fn reads_interfaces_and_memory() {
        let j = r#"[{"ifname":"lo","link_type":"loopback","addr_info":[]},
          {"ifname":"enp1s0","link_type":"ether","addr_info":[{"scope":"link","local":"fe80::1","prefixlen":64},{"scope":"global","local":"10.0.2.15","prefixlen":24}]},
          {"ifname":"wlan0","link_type":"ether","addr_info":[]}]"#;
        let i = parse_interfaces(j, |n| n == "wlan0");
        assert_eq!(i.len(), 2);
        assert_eq!(
            (i[0].address.as_str(), i[0].connected),
            ("10.0.2.15/24", true)
        );
        assert!(i[1].wireless && !i[1].connected);
        assert_eq!(memory("MemTotal:       16000 kB\n"), 16_384_000);
    }
}
