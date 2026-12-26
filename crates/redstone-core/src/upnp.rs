//! Opening a port on the router with UPnP IGD: find the gateway with SSDP,
//! read its description for the WAN connection service, and ask it with SOAP.
//! The same steps backend/upnp.js takes.

use anyhow::{anyhow, bail, Result};
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

const TARGETS: [&str; 5] = [
    "urn:schemas-upnp-org:device:InternetGatewayDevice:1",
    "urn:schemas-upnp-org:service:WANIPConnection:1",
    "urn:schemas-upnp-org:service:WANPPPConnection:1",
    "upnp:rootdevice",
    "ssdp:all",
];

/// This machine's address on the network the default route leaves by.
pub fn local_ipv4() -> Ipv4Addr {
    let s = UdpSocket::bind("0.0.0.0:0").ok();
    s.and_then(|s| { s.connect("8.8.8.8:80").ok()?; s.local_addr().ok() })
        .and_then(|a| match a { SocketAddr::V4(v) if !v.ip().is_unspecified() => Some(*v.ip()), _ => None })
        .unwrap_or(Ipv4Addr::LOCALHOST)
}

fn discover(timeout: Duration) -> Result<String> {
    let local = local_ipv4();
    let bind = if local.is_loopback() { Ipv4Addr::UNSPECIFIED } else { local };
    let sock = UdpSocket::bind((bind, 0))?;
    let _ = sock.set_multicast_ttl_v4(4);
    let _ = sock.set_broadcast(true);
    sock.set_read_timeout(Some(Duration::from_millis(200)))?;
    let search = || for st in TARGETS {
        let m = format!("M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 2\r\nST: {st}\r\n\r\n");
        let _ = sock.send_to(m.as_bytes(), "239.255.255.250:1900");
    };
    let start = Instant::now();
    let mut sent = 0;
    let loc = regex::Regex::new(r"(?i)LOCATION:\s*(\S+)").unwrap();
    let mut buf = [0u8; 4096];
    while start.elapsed() < timeout {
        let at = start.elapsed().as_millis();
        if (sent == 0) || (sent == 1 && at >= 700) || (sent == 2 && at >= 1600) { search(); sent += 1; }
        if let Ok((n, _)) = sock.recv_from(&mut buf) {
            let text = String::from_utf8_lossy(&buf[..n]);
            if !regex::Regex::new(r"(?i)InternetGatewayDevice|WANIPConnection|WANPPPConnection|rootdevice").unwrap().is_match(&text) { continue; }
            if let Some(c) = loc.captures(&text) { return Ok(c[1].trim().to_string()); }
        }
    }
    bail!("No UPnP gateway responded. Make sure UPnP/IGD is enabled in your router settings (also called 'NAT-PMP', 'Miniupnp' or 'UPnP IGD'), and that your firewall isn't blocking Redstone Launcher.")
}

fn client() -> reqwest::Client {
    reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(8)).build().unwrap_or_default()
}

async fn service() -> Result<(String, String)> {
    let desc = tokio::task::spawn_blocking(|| discover(Duration::from_secs(6))).await??;
    let xml = client().get(&desc).send().await?.text().await?;
    let base = reqwest::Url::parse(&desc)?;
    for ty in ["WANIPConnection", "WANPPPConnection"] {
        let re = regex::Regex::new(&format!(r"(?is)<service>.*?<serviceType>([^<]*{ty}[^<]*)</serviceType>.*?<controlURL>([^<]+)</controlURL>.*?</service>")).unwrap();
        if let Some(c) = re.captures(&xml) {
            return Ok((c[1].trim().to_string(), base.join(c[2].trim())?.to_string()));
        }
    }
    bail!("Router has no WAN IP connection service")
}

async fn soap(control: &str, service: &str, action: &str, inner: &str) -> Result<String> {
    let body = format!(r#"<?xml version="1.0"?><s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/" s:encodingStyle="http://schemas.xmlsoap.org/soap/encoding/"><s:Body><u:{action} xmlns:u="{service}">{inner}</u:{action}></s:Body></s:Envelope>"#);
    let r = client().post(control)
        .header("Content-Type", "text/xml; charset=\"utf-8\"")
        .header("SOAPAction", format!("\"{service}#{action}\""))
        .body(body).send().await?;
    let ok = r.status().is_success();
    let code = r.status().as_u16();
    let text = r.text().await.unwrap_or_default();
    if ok { return Ok(text); }
    let err = regex::Regex::new(r"(?i)<errorDescription>([^<]+)<").unwrap().captures(&text).map(|c| c[1].to_string());
    Err(anyhow!(err.unwrap_or_else(|| format!("UPnP action {action} failed (HTTP {code})"))))
}

fn external_of(r: &str) -> Option<String> {
    regex::Regex::new(r"(?i)<NewExternalIPAddress>([^<]*)<").unwrap().captures(r).map(|c| c[1].to_string()).filter(|s| !s.is_empty())
}

fn xml_escape(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;") }

pub struct Opened { pub internal: String, pub external_ip: Option<String> }

pub async fn open_port(port: u16, protocol: &str, description: &str) -> Result<Opened> {
    let (st, ctl) = service().await?;
    let internal = local_ipv4().to_string();
    soap(&ctl, &st, "AddPortMapping", &format!(
        "<NewRemoteHost></NewRemoteHost><NewExternalPort>{port}</NewExternalPort><NewProtocol>{protocol}</NewProtocol><NewInternalPort>{port}</NewInternalPort><NewInternalClient>{internal}</NewInternalClient><NewEnabled>1</NewEnabled><NewPortMappingDescription>{}</NewPortMappingDescription><NewLeaseDuration>0</NewLeaseDuration>",
        xml_escape(description))).await?;
    let external_ip = soap(&ctl, &st, "GetExternalIPAddress", "").await.ok().and_then(|r| external_of(&r));
    Ok(Opened { internal, external_ip })
}

pub async fn close_port(port: u16, protocol: &str) -> Result<()> {
    let (st, ctl) = service().await?;
    soap(&ctl, &st, "DeletePortMapping", &format!("<NewRemoteHost></NewRemoteHost><NewExternalPort>{port}</NewExternalPort><NewProtocol>{protocol}</NewProtocol>")).await?;
    Ok(())
}

pub async fn external_ip() -> Result<Option<String>> {
    let (st, ctl) = service().await?;
    Ok(external_of(&soap(&ctl, &st, "GetExternalIPAddress", "").await?))
}
