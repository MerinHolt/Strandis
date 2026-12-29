//! Network diagnostics and host address selection.

use crate::error::StrandisError;
use crate::platform::CoreConfig;
use crate::types::{NetworkAdapter, NetworkDiagnostics};
use std::net::Ipv4Addr;
use strandis_win32::AdapterInfo;

/// Russian warning shown when the default route appears to use a TUN/VPN.
pub const TUN_WARNING: &str =
    "Маршрут по умолчанию проходит через VPN/TUN-адаптер: подключение может быть нестабильным.";

/// Gathers adapter diagnostics and the default-route warning.
pub fn diagnostics(config: &CoreConfig) -> Result<NetworkDiagnostics, StrandisError> {
    if let Some(provider) = &config.local_addresses {
        let addresses = provider();
        let adapters = if addresses.is_empty() {
            Vec::new()
        } else {
            vec![NetworkAdapter {
                name: "injected".to_string(),
                description: "Injected address provider".to_string(),
                ipv4: addresses,
                gateways: Vec::new(),
                is_up: true,
                is_tun_like: false,
            }]
        };
        return Ok(NetworkDiagnostics {
            adapters,
            default_route_is_tun: false,
            warning: None,
        });
    }
    let raw = strandis_win32::list_adapters()
        .map_err(|error| StrandisError::internal(format!("adapter enumeration failed: {error}")))?;
    let default_route_is_tun = strandis_win32::default_route_is_tun(&raw);
    let adapters = raw
        .iter()
        .map(|adapter| NetworkAdapter {
            name: adapter.name.clone(),
            description: adapter.description.clone(),
            ipv4: adapter
                .ipv4_addresses
                .iter()
                .map(|address| address.to_string())
                .collect(),
            gateways: adapter
                .gateways
                .iter()
                .map(|address| address.to_string())
                .collect(),
            is_up: adapter.is_up,
            is_tun_like: adapter.is_tun_like,
        })
        .collect();
    Ok(NetworkDiagnostics {
        adapters,
        default_route_is_tun,
        warning: if default_route_is_tun {
            Some(TUN_WARNING.to_string())
        } else {
            None
        },
    })
}

/// Whether an IPv4 address is routable on a LAN (not loopback or link-local).
fn is_usable_ipv4(address: Ipv4Addr) -> bool {
    !address.is_loopback() && !address.is_link_local()
}

/// Appends `address` when not already present, preserving first occurrence.
fn push_unique(result: &mut Vec<String>, address: Ipv4Addr) {
    let text = address.to_string();
    if !result.contains(&text) {
        result.push(text);
    }
}

/// Whether an adapter can serve as a physical LAN source.
fn is_physical_adapter(adapter: &AdapterInfo) -> bool {
    adapter.is_up && !adapter.is_loopback && !adapter.is_tun_like
}

/// Ordered, deduplicated advertised IPv4 strings prefering physical LAN adapters.
///
/// Tier 1: usable addresses (non-loopback, non-link-local) from up, non-loopback,
/// non-TUN adapters. Tier 2 (only when tier 1 is empty): usable addresses from up
/// non-loopback TUN-like adapters. Tier 3: link-local and other non-loopback
/// addresses from up adapters. Final fallback: the first address reported by any
/// adapter so the list is never empty when the OS reported something.
fn advertised_addresses(adapters: &[AdapterInfo]) -> Vec<String> {
    let mut result = Vec::new();
    let collect = |result: &mut Vec<String>, predicate: &dyn Fn(&AdapterInfo, Ipv4Addr) -> bool| {
        for adapter in adapters {
            if !adapter.is_up || adapter.is_loopback {
                continue;
            }
            for &address in &adapter.ipv4_addresses {
                if predicate(adapter, address) {
                    push_unique(result, address);
                }
            }
        }
    };

    collect(&mut result, &|adapter, address| {
        is_physical_adapter(adapter) && is_usable_ipv4(address)
    });
    if result.is_empty() {
        collect(&mut result, &|adapter, address| {
            adapter.is_tun_like && is_usable_ipv4(address)
        });
    }
    if result.is_empty() {
        collect(&mut result, &|_, address| !address.is_loopback());
    }
    if result.is_empty() {
        for adapter in adapters {
            if let Some(&address) = adapter.ipv4_addresses.first() {
                push_unique(&mut result, address);
                break;
            }
        }
    }
    result
}

/// Current host advertising addresses (`IPv4` literals).
pub fn host_addresses(config: &CoreConfig) -> Vec<String> {
    if let Some(provider) = &config.local_addresses {
        return provider();
    }
    match strandis_win32::list_adapters() {
        Ok(adapters) => {
            let addresses = advertised_addresses(&adapters);
            if addresses.is_empty() {
                crate::platform::win32_local_addresses()
            } else {
                addresses
            }
        }
        Err(_) => crate::platform::win32_local_addresses(),
    }
}

/// Prefers the first non-loopback, non-link-local IPv4, then any non-loopback
/// IPv4, then any non-loopback, then the first.
pub fn pick_primary_address(addresses: &[String]) -> Option<String> {
    let usable: Vec<&str> = addresses
        .iter()
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .collect();
    if usable.is_empty() {
        return None;
    }
    if let Some(ipv4) = usable.iter().find(|value| {
        value
            .parse::<Ipv4Addr>()
            .map(is_usable_ipv4)
            .unwrap_or(false)
    }) {
        return Some((*ipv4).to_string());
    }
    if let Some(ipv4) = usable.iter().find(|value| {
        value
            .parse::<Ipv4Addr>()
            .map(|address| !address.is_loopback())
            .unwrap_or(false)
    }) {
        return Some((*ipv4).to_string());
    }
    if let Some(other) = usable
        .iter()
        .find(|value| **value != "::1" && !value.starts_with("127."))
    {
        return Some((*other).to_string());
    }
    Some(usable[0].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adapter(
        name: &str,
        ipv4_addresses: &[Ipv4Addr],
        gateways: &[Ipv4Addr],
        is_up: bool,
        is_tun_like: bool,
    ) -> AdapterInfo {
        AdapterInfo {
            name: name.to_string(),
            description: name.to_string(),
            ipv4_addresses: ipv4_addresses.to_vec(),
            gateways: gateways.to_vec(),
            is_up,
            is_loopback: false,
            is_tun_like,
        }
    }

    fn ip(last: u8) -> Ipv4Addr {
        Ipv4Addr::new(192, 168, 0, last)
    }

    #[test]
    fn physical_adapter_wins_over_tun_and_disconnected_adapters() {
        let adapters = vec![
            adapter(
                "prism0",
                &[Ipv4Addr::new(172, 19, 0, 1)],
                &[Ipv4Addr::new(172, 19, 0, 2)],
                true,
                true,
            ),
            adapter(
                "Ethernet",
                &[ip(112)],
                &[Ipv4Addr::new(192, 168, 0, 1)],
                true,
                false,
            ),
            adapter(
                "Bluetooth",
                &[Ipv4Addr::new(169, 254, 161, 217)],
                &[],
                false,
                false,
            ),
        ];
        let addresses = advertised_addresses(&adapters);
        assert_eq!(addresses, vec!["192.168.0.112".to_string()]);
        assert_eq!(
            pick_primary_address(&addresses),
            Some("192.168.0.112".to_string())
        );
    }

    #[test]
    fn tun_wins_over_physical_link_local() {
        let adapters = vec![
            adapter(
                "Ethernet",
                &[Ipv4Addr::new(169, 254, 10, 20)],
                &[],
                true,
                false,
            ),
            adapter("prism0", &[Ipv4Addr::new(172, 19, 0, 1)], &[], true, true),
        ];
        let addresses = advertised_addresses(&adapters);
        assert_eq!(addresses, vec!["172.19.0.1".to_string()]);
        assert_eq!(
            pick_primary_address(&addresses),
            Some("172.19.0.1".to_string())
        );
    }

    #[test]
    fn tun_only_falls_back_to_tun_address() {
        let adapters = vec![adapter(
            "prism0",
            &[Ipv4Addr::new(172, 19, 0, 1)],
            &[],
            true,
            true,
        )];
        assert_eq!(
            advertised_addresses(&adapters),
            vec!["172.19.0.1".to_string()]
        );
    }

    #[test]
    fn link_local_only_falls_back_to_link_local() {
        let adapters = vec![adapter(
            "Ethernet",
            &[Ipv4Addr::new(169, 254, 10, 20)],
            &[],
            true,
            false,
        )];
        assert_eq!(
            advertised_addresses(&adapters),
            vec!["169.254.10.20".to_string()]
        );
    }

    #[test]
    fn loopback_only_preserves_loopback_fallback() {
        let adapters = vec![adapter(
            "Loopback",
            &[Ipv4Addr::LOCALHOST],
            &[],
            true,
            false,
        )];
        assert_eq!(
            advertised_addresses(&adapters),
            vec!["127.0.0.1".to_string()]
        );
        assert_eq!(
            pick_primary_address(&["127.0.0.1".to_string()]),
            Some("127.0.0.1".to_string())
        );
    }

    #[test]
    fn addresses_are_deduplicated_in_order() {
        let adapters = vec![
            adapter("Ethernet", &[ip(112), ip(112)], &[], true, false),
            adapter("Ethernet 2", &[ip(112), ip(113)], &[], true, false),
        ];
        assert_eq!(
            advertised_addresses(&adapters),
            vec!["192.168.0.112".to_string(), "192.168.0.113".to_string()]
        );
    }

    #[test]
    fn pick_primary_address_skips_link_local_when_lan_present() {
        assert_eq!(
            pick_primary_address(&["169.254.1.2".to_string(), "192.168.0.112".to_string()]),
            Some("192.168.0.112".to_string())
        );
    }

    #[test]
    fn pick_primary_address_handles_empty_input() {
        assert_eq!(pick_primary_address(&[]), None);
    }
}
