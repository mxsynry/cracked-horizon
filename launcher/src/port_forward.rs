//! Explicit short TCP leases on the local default router (NAT-PMP, RFC 6886).
use crate::i18n::{tr, trf};
use std::net::{Ipv4Addr, UdpSocket};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lease {
    gateway: Ipv4Addr,
    pub local: u16,
    pub external: u16,
    pub seconds: u32,
}

fn gateway() -> Option<Ipv4Addr> {
    let (tool, args): (&str, &[&str]) = if cfg!(windows) {
        ("powershell.exe", &["-NoProfile", "-NonInteractive", "-Command",
            "(Get-NetRoute -AddressFamily IPv4 -DestinationPrefix '0.0.0.0/0' | Sort-Object { $_.RouteMetric + $_.InterfaceMetric } | Select-Object -First 1).NextHop"])
    } else if cfg!(target_os = "macos") {
        ("/sbin/route", &["-n", "get", "default"])
    } else {
        ("ip", &["-4", "route", "show", "default"])
    };
    let result = crate::process::command(tool).args(args).output().ok()?;
    if !result.status.success() {
        return None;
    }
    let routes = String::from_utf8_lossy(&result.stdout);
    let ip = routes.lines().find_map(|line| {
        let text = line.trim();
        let addr = text
            .strip_prefix("default via ")
            .or_else(|| text.strip_prefix("gateway:"))
            .unwrap_or(text);
        addr.split_whitespace().next()?.parse::<Ipv4Addr>().ok()
    })?;
    ip.is_private().then_some(ip)
}

fn request(local: u16, external: u16, duration: u32) -> [u8; 12] {
    let mut packet = [0; 12];
    packet[1] = 2;
    packet[4..6].copy_from_slice(&local.to_be_bytes());
    packet[6..8].copy_from_slice(&external.to_be_bytes());
    packet[8..].copy_from_slice(&duration.to_be_bytes());
    packet
}

fn response(gateway: Ipv4Addr, port: u16, closing: bool, bytes: &[u8]) -> Option<Lease> {
    if bytes.len() != 16 || bytes[..4] != [0, 130, 0, 0] || bytes[8..10] != port.to_be_bytes() {
        return None;
    }
    let external = u16::from_be_bytes(bytes[10..12].try_into().ok()?);
    let seconds = u32::from_be_bytes(bytes[12..].try_into().ok()?);
    if closing != (seconds == 0) || (!closing && external == 0) {
        return None;
    }
    Some(Lease {
        gateway,
        local: port,
        external,
        seconds,
    })
}

pub fn map(port: u16, release: Option<Lease>) -> Result<Option<Lease>, String> {
    let gateway = gateway().ok_or_else(|| {
        tr("No private IPv4 router found. Check the default route or forward TCP manually.")
            .to_string()
    })?;
    if port < 1024 || release.is_some_and(|lease| lease.gateway != gateway || lease.local != port) {
        return Err(tr(
            "Network or server port changed. The previous lease will expire automatically.",
        )
        .into());
    }
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).map_err(|e| e.to_string())?;
    socket.connect((gateway, 5351)).map_err(|e| e.to_string())?;
    let packet = if release.is_some() {
        request(port, 0, 0)
    } else {
        request(port, port, 3600)
    };
    let mut reply = [0; 32];
    for delay in [250, 500, 1000, 2000] {
        socket
            .set_read_timeout(Some(Duration::from_millis(delay)))
            .map_err(|e| e.to_string())?;
        socket.send(&packet).map_err(|e| e.to_string())?;
        let Ok(size) = socket.recv(&mut reply) else {
            continue;
        };
        if let Some(lease) = response(gateway, port, release.is_some(), &reply[..size]) {
            return Ok(if release.is_some() { None } else { Some(lease) });
        }
        break;
    }
    Err(trf("Router did not confirm NAT-PMP. Check the router and firewall for TCP {port}. Carrier NAT can block public access.", &[("port", &port.to_string())]))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mapping_validates_opcode_result_internal_port_and_lifetime() {
        let router = Ipv4Addr::new(192, 168, 1, 1);
        assert_eq!(
            request(25565, 25565, 3600),
            [0, 2, 0, 0, 99, 221, 99, 221, 0, 0, 14, 16]
        );
        assert_eq!(
            request(25565, 0, 0),
            [0, 2, 0, 0, 99, 221, 0, 0, 0, 0, 0, 0]
        );
        let mut bytes = [0, 130, 0, 0, 0, 0, 0, 1, 99, 221, 99, 222, 0, 0, 14, 16];
        assert_eq!(
            response(router, 25565, false, &bytes).unwrap().external,
            25566
        );
        assert!(response(router, 25564, false, &bytes).is_none());
        assert!(response(router, 25565, true, &bytes).is_none());
        assert!(response(router, 25565, false, &bytes[..15]).is_none());
        bytes[12..].fill(0);
        assert!(response(router, 25565, true, &bytes).is_some());
        bytes[3] = 2;
        assert!(response(router, 25565, true, &bytes).is_none());
        bytes[3] = 0;
        bytes[1] = 129;
        assert!(response(router, 25565, true, &bytes).is_none());
    }
}
