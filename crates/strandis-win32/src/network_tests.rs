use super::*;

fn adapter(
    name: &str,
    is_up: bool,
    is_loopback: bool,
    is_tun_like: bool,
    gateways: &[&str],
) -> AdapterInfo {
    AdapterInfo {
        name: name.to_string(),
        description: name.to_string(),
        ipv4_addresses: Vec::new(),
        gateways: gateways
            .iter()
            .map(|value| value.parse().expect("valid gateway"))
            .collect(),
        is_up,
        is_loopback,
        is_tun_like,
    }
}

#[test]
fn physical_up_adapter_with_gateway_beats_tun() {
    let adapters = [
        adapter("Ethernet", true, false, false, &["192.168.1.1"]),
        adapter("WireGuard Tunnel", true, false, true, &["10.0.0.1"]),
    ];
    assert!(!default_route_is_tun(&adapters));
}

#[test]
fn only_tun_up_with_gateway_reports_tun() {
    let adapters = [
        adapter("Ethernet", false, false, false, &["192.168.1.1"]),
        adapter("sing-box", true, false, true, &["172.19.0.1"]),
    ];
    assert!(default_route_is_tun(&adapters));
}

#[test]
fn missing_gateways_or_down_adapters_are_not_a_tun_route() {
    let none = [adapter("Ethernet", true, false, false, &[])];
    assert!(!default_route_is_tun(&none));
    let down_tun = [adapter("WireGuard", false, false, true, &["10.0.0.1"])];
    assert!(!default_route_is_tun(&down_tun));
    let loopback = [adapter("Loopback", true, true, false, &["127.0.0.1"])];
    assert!(!default_route_is_tun(&loopback));
    assert!(!default_route_is_tun(&[]));
}

#[test]
fn tun_markers_match_case_insensitively() {
    assert!(text_is_tun_like("WireGuard Tunnel"));
    assert!(text_is_tun_like("TAP-Windows Adapter V9"));
    assert!(text_is_tun_like("sing-box"));
    assert!(text_is_tun_like("PRISM"));
    assert!(!text_is_tun_like("Realtek PCIe GbE Family Controller"));
}
