mod render;
mod tailscale;

use std::path::{Path, PathBuf};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() != 1 {
        eprintln!("usage: mdview <file.md>");
        std::process::exit(2);
    }
    let path = PathBuf::from(&args[0]);
    if std::fs::File::open(&path).is_err() {
        eprintln!("mdview: cannot read '{}'", path.display());
        std::process::exit(1);
    }

    let info = tailscale::detect();
    // Bind only to the tailscale interface, or loopback when tailscale is
    // unavailable; never 0.0.0.0, which would expose the file to other networks.
    let bind_host = info.ip.as_deref().unwrap_or("127.0.0.1");
    let server = match tiny_http::Server::http(format!("{bind_host}:0")) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("mdview: failed to bind to {bind_host}: {e}");
            std::process::exit(1);
        }
    };
    let port = server.server_addr().to_ip().map(|a| a.port()).unwrap_or(0);

    let (url, note) = tailscale::pick_url(&info, port);
    if let Some(note) = note {
        eprintln!("mdview: {note}");
    }
    println!("mdview: serving {}", path.display());
    println!("Open: {url}");
    println!("Press Ctrl-C to stop.");

    let mut allowed_hosts = vec!["127.0.0.1".to_string(), "localhost".to_string()];
    if let Some(name) = &info.dns_name {
        allowed_hosts.push(name.clone());
    }
    if let Some(ip) = &info.ip {
        allowed_hosts.push(ip.clone());
    }

    serve(&server, &path, &allowed_hosts);
}

/// Hostnames this server accepts. Anything else gets a 404: without this
/// check a hostile webpage could DNS-rebind into reading the file.
fn host_allowed(headers: &[tiny_http::Header], allowed: &[String]) -> bool {
    let Some(value) = headers
        .iter()
        .find(|h| h.field.equiv("Host"))
        .map(|h| h.value.as_str())
    else {
        return false;
    };
    // Strip optional :port, keeping IPv6 literals like [fd7a::1]:1234 intact.
    let host = match value.rsplit_once(':') {
        Some((h, port)) if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) => h,
        _ => value,
    };
    let host = host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim_end_matches('.');
    allowed.iter().any(|a| a == host)
}

fn serve(server: &tiny_http::Server, path: &Path, allowed_hosts: &[String]) {
    for request in server.incoming_requests() {
        let (body, status) = if request.url() != "/" || !host_allowed(request.headers(), allowed_hosts) {
            (render::not_found_page(), 404)
        } else {
            render::render_page(path)
        };
        let data = body.into_bytes();
        let len = data.len();
        let response = tiny_http::Response::new(
            tiny_http::StatusCode(status),
            vec![
                tiny_http::Header::from_bytes(
                    &b"Content-Type"[..],
                    &b"text/html; charset=utf-8"[..],
                )
                .expect("valid header"),
            ],
            std::io::Cursor::new(data),
            Some(len),
            None,
        );
        let _ = request.respond(response);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpStream;

    fn get(port: u16, path: &str) -> String {
        get_with_host(port, path, "localhost")
    }

    fn get_with_host(port: u16, path: &str, host: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(stream, "GET {path} HTTP/1.0\r\nHost: {host}\r\n\r\n").unwrap();
        let mut buf = Vec::new();
        stream.read_to_end(&mut buf).unwrap();
        String::from_utf8_lossy(&buf).into_owned()
    }

    #[test]
    fn serves_document_and_404s_other_paths() {
        let path = std::env::temp_dir().join(format!("mdview-it-{}.md", std::process::id()));
        std::fs::write(&path, "# Hello\n\nworld\n").unwrap();

        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let port = server.server_addr().to_ip().unwrap().port();
        let p = path.clone();
        let allowed: Vec<String> = vec!["localhost".into(), "127.0.0.1".into()];
        std::thread::spawn(move || serve(&server, &p, &allowed));

        let doc = get(port, "/");
        assert!(doc.starts_with("HTTP/1.0 200"), "{doc}");
        assert!(doc.contains("<h1 id=\"hello\">Hello"), "{doc}");
        assert!(doc.contains("world"));

        let nf = get(port, "/etc/passwd");
        assert!(nf.starts_with("HTTP/1.0 404"), "{nf}");
        assert!(!nf.contains("root"), "no filesystem contents leaked");

        let evil = get_with_host(port, "/", "evil.example.com");
        assert!(evil.starts_with("HTTP/1.0 404"), "{evil}");
        assert!(!evil.contains("Hello"), "rebound host gets no document");

        std::fs::remove_file(&path).ok();
    }
}
