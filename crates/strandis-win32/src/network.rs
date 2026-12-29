//! IPv4 network adapter enumeration and TUN/VPN default-route diagnostics.
//!
//! Adapter data comes from `GetAdaptersAddresses(AF_INET)` with gateway,
//! anycast, multicast and DNS entries skipped. TUN detection combines the
//! interface type (`IF_TYPE_TUNNEL`, `IF_TYPE_PPP`) with adapter name and
//! description markers used by common tunnel clients.

use crate::error::CaptureError;
use std::mem::size_of;
use std::net::Ipv4Addr;
use std::ptr;
use std::slice;
use windows_sys::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, ERROR_NO_DATA, ERROR_SUCCESS};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GetAdaptersAddresses, GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST,
    GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST, IF_TYPE_PPP, IF_TYPE_SOFTWARE_LOOPBACK,
    IF_TYPE_TUNNEL, IP_ADAPTER_ADDRESSES_LH, IP_ADAPTER_GATEWAY_ADDRESS_LH,
    IP_ADAPTER_UNICAST_ADDRESS_LH,
};
use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows_sys::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN, SOCKET_ADDRESS};

const TUN_MARKERS: &[&str] = &[
    "tap-windows",
    "wintun",
    "wireguard",
    "tailscale",
    "zerotier",
    "openvpn",
    "sing-box",
    "singbox",
    "clash",
    "mihomo",
    "tun",
    "vpn",
    "ppp",
    "prism",
];

/// One IPv4 network adapter as reported by the OS.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterInfo {
    pub name: String,
    pub description: String,
    pub ipv4_addresses: Vec<Ipv4Addr>,
    pub gateways: Vec<Ipv4Addr>,
    pub is_up: bool,
    pub is_loopback: bool,
    pub is_tun_like: bool,
}

fn text_is_tun_like(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    TUN_MARKERS.iter().any(|marker| lower.contains(marker))
}

/// Whether the default route appears to leave through a TUN/VPN adapter:
/// any up non-TUN adapter with a gateway means the physical path wins.
pub fn default_route_is_tun(adapters: &[AdapterInfo]) -> bool {
    let physical_gateway = adapters
        .iter()
        .any(|adapter| adapter.is_up && !adapter.is_tun_like && !adapter.gateways.is_empty());
    if physical_gateway {
        return false;
    }
    adapters
        .iter()
        .any(|adapter| adapter.is_up && adapter.is_tun_like && !adapter.gateways.is_empty())
}

fn wide_string(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    while len < 1024 {
        let unit = unsafe { *ptr.add(len) };
        if unit == 0 {
            break;
        }
        len += 1;
    }
    let units = unsafe { slice::from_raw_parts(ptr, len) };
    String::from_utf16_lossy(units)
}

unsafe fn ipv4_from_socket_address(address: &SOCKET_ADDRESS) -> Option<Ipv4Addr> {
    if address.lpSockaddr.is_null() || address.iSockaddrLength < size_of::<SOCKADDR_IN>() as i32 {
        return None;
    }
    let inet = &*address.lpSockaddr.cast::<SOCKADDR_IN>();
    if inet.sin_family != AF_INET {
        return None;
    }
    let bytes = inet.sin_addr.S_un.S_un_b;
    Some(Ipv4Addr::new(
        bytes.s_b1, bytes.s_b2, bytes.s_b3, bytes.s_b4,
    ))
}

fn parse_adapters(buffer: &[u64]) -> Vec<AdapterInfo> {
    let mut adapters = Vec::new();
    let mut current = buffer.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
    while !current.is_null() {
        let adapter = unsafe { &*current };
        let name = wide_string(adapter.FriendlyName);
        let description = wide_string(adapter.Description);
        let if_type = adapter.IfType;
        let is_loopback = if_type == IF_TYPE_SOFTWARE_LOOPBACK;
        let is_up = adapter.OperStatus == IfOperStatusUp;
        let is_tun_like = if_type == IF_TYPE_TUNNEL
            || if_type == IF_TYPE_PPP
            || text_is_tun_like(&name)
            || text_is_tun_like(&description);
        let mut ipv4_addresses = Vec::new();
        let mut unicast = adapter.FirstUnicastAddress as *const IP_ADAPTER_UNICAST_ADDRESS_LH;
        while !unicast.is_null() {
            let entry = unsafe { &*unicast };
            if let Some(address) = unsafe { ipv4_from_socket_address(&entry.Address) } {
                ipv4_addresses.push(address);
            }
            unicast = entry.Next;
        }
        let mut gateways = Vec::new();
        let mut gateway = adapter.FirstGatewayAddress as *const IP_ADAPTER_GATEWAY_ADDRESS_LH;
        while !gateway.is_null() {
            let entry = unsafe { &*gateway };
            if let Some(address) = unsafe { ipv4_from_socket_address(&entry.Address) } {
                gateways.push(address);
            }
            gateway = entry.Next;
        }
        adapters.push(AdapterInfo {
            name,
            description,
            ipv4_addresses,
            gateways,
            is_up,
            is_loopback,
            is_tun_like,
        });
        current = adapter.Next;
    }
    adapters
}

/// Enumerate IPv4 adapters with gateways (anycast/multicast/DNS skipped).
pub fn list_adapters() -> Result<Vec<AdapterInfo>, CaptureError> {
    let flags = GAA_FLAG_INCLUDE_GATEWAYS
        | GAA_FLAG_SKIP_ANYCAST
        | GAA_FLAG_SKIP_MULTICAST
        | GAA_FLAG_SKIP_DNS_SERVER;
    let mut buffer: Vec<u64> = Vec::new();
    for _ in 0..6 {
        let mut size = (buffer.len() * size_of::<u64>()) as u32;
        let pointer = if buffer.is_empty() {
            ptr::null_mut()
        } else {
            buffer.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH
        };
        let result =
            unsafe { GetAdaptersAddresses(AF_INET as u32, flags, ptr::null(), pointer, &mut size) };
        match result {
            ERROR_SUCCESS => return Ok(parse_adapters(&buffer)),
            ERROR_NO_DATA => return Ok(Vec::new()),
            ERROR_BUFFER_OVERFLOW => {
                let bytes = (size as usize).max(16 * 1024);
                buffer = vec![0u64; bytes.div_ceil(size_of::<u64>())];
            }
            other => return Err(CaptureError::Network(other)),
        }
    }
    Err(CaptureError::Network(ERROR_BUFFER_OVERFLOW))
}

/// Up, non-loopback IPv4 addresses in stable adapter/address order, deduped.
pub fn local_ipv4_addresses() -> Result<Vec<Ipv4Addr>, CaptureError> {
    let adapters = list_adapters()?;
    let mut result = Vec::new();
    for adapter in &adapters {
        if !adapter.is_up || adapter.is_loopback {
            continue;
        }
        for address in &adapter.ipv4_addresses {
            if !result.contains(address) {
                result.push(*address);
            }
        }
    }
    Ok(result)
}

#[cfg(test)]
#[path = "network_tests.rs"]
mod tests;
