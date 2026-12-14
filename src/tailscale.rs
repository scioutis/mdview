use serde_json::Value;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct TailscaleInfo {
    pub dns_name: Option<String>,
    pub ip: Option<String>,
}

/// Parse `tailscale status --self=true --json` output into (DNSName, first IP).
pub fn parse_status(json: &str) -> TailscaleInfo {
    let mut info = TailscaleInfo::default();
    if let Ok(v) = serde_json::from_str::<Value>(json)
        && let Some(self_node) = v.get("Self")
    {
        info.dns_name = self_node
            .get("DNSName")
            .and_then(Value::as_str)
            .map(|s| s.trim_end_matches('.').to_string())
            .filter(|s| !s.is_empty());
        info.ip = self_node
            .get("TailscaleIPs")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .and_then(Value::as_str)
            .map(str::to_string)
            .filter(|s| !s.is_empty());
    }
    info
}

/// Run the tailscale CLI; any failure yields an empty info (callers fall back).
pub fn detect() -> TailscaleInfo {
    std::process::Command::new("tailscale")
        .args(["status", "--self=true", "--json"])
        .output()
        .map(|o| parse_status(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_default()
}

/// Choose the URL to print: MagicDNS name, else tailscale IP, else localhost.
/// Returns (url, note) where note explains any fallback.
pub fn pick_url(info: &TailscaleInfo, port: u16) -> (String, Option<String>) {
    if let Some(name) = &info.dns_name {
        (format!("http://{name}:{port}/"), None)
    } else if let Some(ip) = &info.ip {
        (
            format!("http://{ip}:{port}/"),
            Some("MagicDNS unavailable; using tailscale IP".to_string()),
        )
    } else {
        (
            format!("http://127.0.0.1:{port}/"),
            Some("WARNING: tailscale unavailable; localhost only".to_string()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HAPPY: &str = r#"{
        "Version": "1.104.2",
        "Self": {
            "HostName": "frame",
            "DNSName": "frame.tail77e89.ts.net.",
            "TailscaleIPs": ["100.67.146.100", "fd7a:115c:a1e0::9133:9264"]
        }
    }"#;

    #[test]
    fn parses_happy_path() {
        let info = parse_status(HAPPY);
        assert_eq!(info.dns_name.as_deref(), Some("frame.tail77e89.ts.net"));
        assert_eq!(info.ip.as_deref(), Some("100.67.146.100"));
    }

    #[test]
    fn parses_missing_dns_name() {
        let json = r#"{"Self": {"TailscaleIPs": ["100.1.2.3"]}}"#;
        let info = parse_status(json);
        assert_eq!(info.dns_name, None);
        assert_eq!(info.ip.as_deref(), Some("100.1.2.3"));
    }

    #[test]
    fn parses_missing_both() {
        assert_eq!(parse_status(r#"{"Self": {}}"#), TailscaleInfo::default());
        assert_eq!(parse_status("not json"), TailscaleInfo::default());
        assert_eq!(parse_status("{}"), TailscaleInfo::default());
    }

    #[test]
    fn url_branches() {
        let full = TailscaleInfo {
            dns_name: Some("frame.tail77e89.ts.net".into()),
            ip: Some("100.67.146.100".into()),
        };
        assert_eq!(
            pick_url(&full, 39417),
            ("http://frame.tail77e89.ts.net:39417/".into(), None)
        );

        let ip_only = TailscaleInfo {
            dns_name: None,
            ip: Some("100.67.146.100".into()),
        };
        let (url, note) = pick_url(&ip_only, 80);
        assert_eq!(url, "http://100.67.146.100:80/");
        assert!(note.unwrap().contains("tailscale IP"));

        let none = TailscaleInfo::default();
        let (url, note) = pick_url(&none, 80);
        assert_eq!(url, "http://127.0.0.1:80/");
        assert!(note.unwrap().contains("WARNING"));
    }
}
