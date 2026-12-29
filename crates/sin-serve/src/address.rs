//! Which devices are at home, and where they find this computer.

use std::net::{IpAddr, Ipv4Addr, UdpSocket};

/// Whether this address is of the network at home, not of the internet.
pub(crate) const fn is_home(address: IpAddr) -> bool {
    match address.to_canonical() {
        IpAddr::V4(at) => at.is_private() || at.is_loopback() || at.is_link_local(),
        IpAddr::V6(at) => at.is_loopback() || at.is_unique_local() || at.is_unicast_link_local(),
    }
}

/// This computer's address on the network at home, if it is on one.
pub(crate) fn here() -> Option<IpAddr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    // WHY: this sends nothing; it only makes the system choose the network it would use
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    let address = socket.local_addr().ok()?.ip();
    Some(address).filter(|address| !address.is_unspecified() && is_home(*address))
}

/// Whether a browser asked for this computer by its number, and not by a
/// name some page on the internet has pointed here.
pub(crate) fn is_numbered(host: &str) -> bool {
    let name = host.rsplit_once(':').map_or(host, |(name, _)| name);
    name == "localhost" || name.trim_matches(['[', ']']).parse::<IpAddr>().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_addresses_at_home_are_home() {
        let is_home = |text: &str| is_home(text.parse().expect("an address"));
        for home in ["192.168.1.7", "10.0.0.2", "172.20.0.9", "127.0.0.1", "fe80::1", "fd00::5"] {
            assert!(is_home(home), "{home}");
        }
        for away in ["8.8.8.8", "172.32.0.1", "100.64.0.3", "2001:db8::1", "::ffff:9.9.9.9"] {
            assert!(!is_home(away), "{away}");
        }
        assert!(is_home("::ffff:192.168.1.7"), "an old address written as a new one");
    }

    #[test]
    fn this_computer_is_at_home_or_nowhere() {
        assert!(here().is_none_or(is_home));
    }

    #[test]
    fn a_name_from_the_internet_is_not_a_number() {
        for host in ["192.168.1.7:8420", "127.0.0.1", "localhost:80", "[fe80::1]:8420"] {
            assert!(is_numbered(host), "{host}");
        }
        for host in ["", "evil.example", "evil.example:8420", "192.168.1.7.evil.example"] {
            assert!(!is_numbered(host), "{host}");
        }
    }
}
