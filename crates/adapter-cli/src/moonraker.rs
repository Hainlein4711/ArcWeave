use std::fs;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub struct MoonrakerUploadOptions {
    pub host: String,
    pub file_path: String,
    pub remote_filename: Option<String>,
    pub api_key: Option<String>,
    pub start_print: bool,
}

pub fn upload_to_moonraker(opts: &MoonrakerUploadOptions) -> Result<String, String> {
    let data = fs::read(&opts.file_path)
        .map_err(|e| format!("failed to read '{}': {e}", opts.file_path))?;
    upload_bytes_to_moonraker(opts, &data)
}

pub fn upload_bytes_to_moonraker(
    opts: &MoonrakerUploadOptions,
    data: &[u8],
) -> Result<String, String> {
    let (connect_addr, host_header, base_path) = parse_http_host(&opts.host)?;
    let default_name = Path::new(&opts.file_path)
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty())
        .unwrap_or("arcweave_job.gcode");
    let filename = sanitize_filename(opts.remote_filename.as_deref().unwrap_or(default_name));

    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let boundary = format!("----ArcWeaveBoundary{nonce}");
    let body = build_multipart_body(&boundary, &filename, data, opts.start_print);

    let endpoint = format!("{base_path}/server/files/upload");
    let mut header = format!(
        "POST {endpoint} HTTP/1.1\r\n\
         Host: {host_header}\r\n\
         User-Agent: ArcWeave-CLI/{}\r\n\
         Content-Type: multipart/form-data; boundary={boundary}\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n",
        env!("CARGO_PKG_VERSION"),
        body.len()
    );
    if let Some(key) = opts.api_key.as_deref().map(str::trim).filter(|k| !k.is_empty()) {
        let clean_key: String = key.chars().filter(|&c| c != '\r' && c != '\n').collect();
        header.push_str(&format!("X-Api-Key: {clean_key}\r\n"));
    }
    header.push_str("\r\n");

    let addr = connect_addr
        .to_socket_addrs()
        .map_err(|e| format!("failed to resolve '{connect_addr}': {e}"))?
        .next()
        .ok_or_else(|| format!("no socket address resolved for '{connect_addr}'"))?;

    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(10))
        .map_err(|e| format!("failed to connect to '{connect_addr}': {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(60)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(60)));

    stream
        .write_all(header.as_bytes())
        .and_then(|()| stream.write_all(&body))
        .and_then(|()| stream.flush())
        .map_err(|e| format!("failed sending Moonraker HTTP request: {e}"))?;

    let mut raw_resp = Vec::new();
    stream
        .read_to_end(&mut raw_resp)
        .map_err(|e| format!("failed reading Moonraker HTTP response: {e}"))?;

    let (status, resp_body) = parse_http_response(&raw_resp)?;
    if !(200..=299).contains(&status) {
        return Err(format!("Moonraker returned HTTP {status}: {resp_body}"));
    }
    Ok(resp_body)
}

fn parse_http_host(raw: &str) -> Result<(String, String, String), String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Moonraker --host must not be empty".to_string());
    }
    if trimmed.starts_with("https://") {
        return Err(
            "HTTPS endpoints are not supported by ArcWeave's zero-dependency Moonraker uploader; \
             use plain HTTP on your LAN (e.g. http://192.168.1.50:7125) or curl for TLS reverse proxies"
                .to_string(),
        );
    }
    let without_scheme = trimmed.strip_prefix("http://").unwrap_or(trimmed);
    let (authority, path) = match without_scheme.find('/') {
        Some(idx) => (&without_scheme[..idx], without_scheme[idx..].trim_end_matches('/')),
        None => (without_scheme, ""),
    };
    if authority.is_empty() {
        return Err(format!("invalid Moonraker host '{raw}'"));
    }

    let (host, port) = if authority.starts_with('[') {
        if let Some(end) = authority.find(']') {
            let h = &authority[..=end];
            let rest = &authority[end + 1..];
            if let Some(port_str) = rest.strip_prefix(':') {
                let p: u16 = port_str
                    .parse()
                    .map_err(|_| format!("invalid port '{port_str}' in '{raw}'"))?;
                (h.to_string(), p)
            } else {
                (h.to_string(), 7125)
            }
        } else {
            return Err(format!("unclosed IPv6 literal in '{raw}'"));
        }
    } else if let Some((h, port_str)) = authority.rsplit_once(':') {
        let p: u16 = port_str
            .parse()
            .map_err(|_| format!("invalid port '{port_str}' in '{raw}'"))?;
        (h.to_string(), p)
    } else {
        (authority.to_string(), 7125)
    };

    let connect_addr = format!("{host}:{port}");
    Ok((connect_addr.clone(), connect_addr, path.to_string()))
}

fn sanitize_filename(name: &str) -> String {
    name.chars()
        .map(|c| match c {
            '"' | '\r' | '\n' => '_',
            _ => c,
        })
        .collect()
}

fn build_multipart_body(
    boundary: &str,
    filename: &str,
    data: &[u8],
    start_print: bool,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 512);
    out.extend_from_slice(
        format!(
            "--{boundary}\r\n\
             Content-Disposition: form-data; name=\"root\"\r\n\r\n\
             gcodes\r\n"
        )
        .as_bytes(),
    );
    if start_print {
        out.extend_from_slice(
            format!(
                "--{boundary}\r\n\
                 Content-Disposition: form-data; name=\"print\"\r\n\r\n\
                 true\r\n"
            )
            .as_bytes(),
        );
    }
    out.extend_from_slice(
        format!(
            "--{boundary}\r\n\
             Content-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\n\
             Content-Type: application/octet-stream\r\n\r\n"
        )
        .as_bytes(),
    );
    out.extend_from_slice(data);
    out.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    out
}

fn parse_http_response(raw: &[u8]) -> Result<(u16, String), String> {
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| "malformed HTTP response from Moonraker (missing header terminator)".to_string())?;
    let headers_str = String::from_utf8_lossy(&raw[..split]);
    let status_line = headers_str
        .lines()
        .next()
        .ok_or_else(|| "empty HTTP response status line".to_string())?;
    let status_code = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| format!("invalid HTTP status line '{status_line}'"))?;

    let raw_body = &raw[split + 4..];
    let is_chunked = headers_str
        .lines()
        .any(|line| line.to_ascii_lowercase().contains("transfer-encoding: chunked"));
    let body_bytes = if is_chunked {
        decode_chunked_body(raw_body)
    } else {
        raw_body.to_vec()
    };
    Ok((
        status_code,
        String::from_utf8_lossy(&body_bytes).trim().to_string(),
    ))
}

fn decode_chunked_body(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos < raw.len() {
        let Some(crlf) = raw[pos..].windows(2).position(|w| w == b"\r\n") else {
            break;
        };
        let size_line = String::from_utf8_lossy(&raw[pos..pos + crlf]);
        let hex_part = size_line.split(';').next().unwrap_or("").trim();
        let Ok(chunk_len) = usize::from_str_radix(hex_part, 16) else {
            break;
        };
        pos += crlf + 2;
        if chunk_len == 0 || pos + chunk_len > raw.len() {
            break;
        }
        out.extend_from_slice(&raw[pos..pos + chunk_len]);
        pos += chunk_len;
        if raw[pos..].starts_with(b"\r\n") {
            pos += 2;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn rejects_https_and_parses_default_port() {
        assert!(parse_http_host("https://printer.local").is_err());
        let (addr, hdr, path) = parse_http_host("http://192.168.1.42").unwrap();
        assert_eq!(addr, "192.168.1.42:7125");
        assert_eq!(hdr, "192.168.1.42:7125");
        assert_eq!(path, "");

        let (addr2, _, path2) = parse_http_host("127.0.0.1:8080/moonraker/").unwrap();
        assert_eq!(addr2, "127.0.0.1:8080");
        assert_eq!(path2, "/moonraker");
    }

    #[test]
    fn uploads_multipart_gcode_to_mock_moonraker() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();

        let server = thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let _ = sock.set_read_timeout(Some(Duration::from_secs(5)));

            let mut buf = Vec::new();
            let mut tmp = [0u8; 1024];
            let mut header_end = None;
            let mut content_len = 0usize;
            loop {
                let n = sock.read(&mut tmp).unwrap();
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&tmp[..n]);
                if header_end.is_none()
                    && let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n")
                {
                    header_end = Some(pos + 4);
                    let hdr = String::from_utf8_lossy(&buf[..pos]);
                    for line in hdr.lines() {
                        if let Some(val) = line
                            .split_once(':')
                            .filter(|(k, _)| k.eq_ignore_ascii_case("content-length"))
                            .map(|(_, v)| v.trim())
                        {
                            content_len = val.parse().unwrap_or(0);
                        }
                    }
                }
                if let Some(end) = header_end
                    && buf.len() >= end + content_len
                {
                    break;
                }
            }

            let resp_body = r#"{"item":{"path":"arcweave_vase.gcode"},"action":"create_file"}"#;
            let resp = format!(
                "HTTP/1.1 201 Created\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp_body}",
                resp_body.len()
            );
            sock.write_all(resp.as_bytes()).unwrap();
            buf
        });

        let opts = MoonrakerUploadOptions {
            host: format!("http://127.0.0.1:{port}"),
            file_path: "local_job.gcode".to_string(),
            remote_filename: Some("arcweave_vase.gcode".to_string()),
            api_key: Some("secret-key".to_string()),
            start_print: true,
        };
        let payload = b"G28\nG1 X10 Y10 Z1.5 E0.4 F1200\n";
        let resp = upload_bytes_to_moonraker(&opts, payload).unwrap();
        assert!(resp.contains("create_file"));

        let req_bytes = server.join().unwrap();
        let req_text = String::from_utf8_lossy(&req_bytes);
        assert!(req_text.starts_with("POST /server/files/upload HTTP/1.1\r\n"));
        assert!(req_text.contains("X-Api-Key: secret-key\r\n"));
        assert!(req_text.contains("name=\"root\"\r\n\r\ngcodes\r\n"));
        assert!(req_text.contains("name=\"print\"\r\n\r\ntrue\r\n"));
        assert!(req_text.contains("filename=\"arcweave_vase.gcode\""));
        assert!(req_text.contains("G1 X10 Y10 Z1.5 E0.4 F1200"));
    }
}
