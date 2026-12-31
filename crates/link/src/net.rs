//! Where a gateway is and how it is reached.

use iroh::endpoint::{BindOpts, presets};
use iroh::{Endpoint, EndpointAddr, EndpointId, RelayMode, RelayUrl, SecretKey, TransportAddr};
use serde::{Deserialize, Serialize};
use std::net::{Ipv4Addr, Ipv6Addr};
use std::sync::Once;

/// How devices and gateway find each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Reach {
    /// Over the public relays and address service of iroh; works from everywhere.
    #[default]
    Public,
    /// Over the operator's own relay only.
    OwnRelay,
    /// Without a relay: only inside one network, and only while the address stays the same.
    Direct,
}

/// Everything a device has to remember about its gateway.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gateway {
    pub id: String,
    pub reach: Reach,
    pub relay: Option<String>,
    #[serde(default)]
    pub addrs: Vec<String>,
}

impl Gateway {
    pub fn from_addr(addr: &EndpointAddr, reach: Reach) -> Self {
        Self {
            id: addr.id.to_string(),
            reach,
            relay: addr.relay_urls().next().map(|u| u.to_string()),
            addrs: addr.ip_addrs().take(4).map(|a| a.to_string()).collect(),
        }
    }

    pub fn addr(&self) -> Option<EndpointAddr> {
        let id: EndpointId = self.id.parse().ok()?;
        let relay = self.relay.iter().filter_map(|r| r.parse::<RelayUrl>().ok()).map(TransportAddr::Relay);
        let ips = self.addrs.iter().filter_map(|a| a.parse().ok()).map(TransportAddr::Ip);
        Some(EndpointAddr::from_parts(id, relay.chain(ips)))
    }
}

/// Both HTTP and iroh use rustls with ring; rustls wants to be told once.
pub fn init_tls() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // iroh brings its own, stronger key exchange; this one is for plain HTTPS
        #[allow(deprecated)]
        rustls::crypto::ring::default_provider().install_default().ok();
    });
}

pub fn new_secret() -> [u8; 32] {
    let mut k = [0; 32];
    getrandom::fill(&mut k).expect("the system has no randomness");
    k
}

/// The id others see of a device with this secret.
pub fn device_id(secret: &[u8; 32]) -> String {
    SecretKey::from_bytes(secret).public().to_string()
}

/// `alpns`: the protocols to accept; empty for a device, which only calls.
pub async fn bind(secret: &[u8; 32], reach: Reach, relay: Option<&str>, alpns: Vec<Vec<u8>>) -> Result<Endpoint, String> {
    bind_to(secret, reach, relay, alpns, 0).await
}

/// Like `bind`, on this UDP port. Fails if it is taken; 0 = any free one.
pub async fn bind_to(secret: &[u8; 32], reach: Reach, relay: Option<&str>, alpns: Vec<Vec<u8>>, port: u16) -> Result<Endpoint, String> {
    init_tls();
    let b = match reach {
        Reach::Public => Endpoint::builder(presets::N0),
        Reach::OwnRelay => {
            let url: RelayUrl = relay.unwrap_or("").parse().map_err(|e| format!("relay address: {e}"))?;
            Endpoint::builder(presets::Minimal).relay_mode(RelayMode::custom([url]))
        }
        Reach::Direct => Endpoint::builder(presets::Minimal).relay_mode(RelayMode::Disabled),
    };
    let b = match port {
        0 => b,
        // IPv6 may be missing, as with the addresses iroh takes by itself
        _ => b
            .bind_addr((Ipv4Addr::UNSPECIFIED, port))
            .and_then(|b| b.bind_addr_with_opts((Ipv6Addr::UNSPECIFIED, port), BindOpts::default().set_is_required(false)))
            .map_err(|e| e.to_string())?,
    };
    // for trying out whether the relay alone would do
    let b = if std::env::var_os("MINDPALACE_RELAY_ONLY").is_some() { b.clear_ip_transports() } else { b };
    b.secret_key(SecretKey::from_bytes(secret)).alpns(alpns).bind().await.map_err(|e| e.to_string())
}
