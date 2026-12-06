use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use anyhow::{Result, anyhow, bail};
use serde::Serialize;

use crate::config::Config;

const CONNECT_TIMEOUT: Duration = Duration::from_millis(750);
const IO_TIMEOUT: Duration = Duration::from_millis(3000);

#[derive(Serialize)]
struct SharedFileQuery<'a> {
    #[serde(rename = "modId")]
    mod_id: &'a str,
    #[serde(rename = "fileName")]
    file_name: &'a str,
}

pub fn fetch_token(config: &Config) -> Result<String> {
    let (status, body) = request(config, "GET", "/token", None)?;
    if status != 200 {
        bail!("Rai Pal is not authenticated (status {status})");
    }

    let token = body.trim();
    if token.is_empty() {
        bail!("Rai Pal returned an empty auth token");
    }

    Ok(token.to_string())
}

pub fn read_shared_file(config: &Config, mod_id: &str, file_name: &str) -> Result<Option<String>> {
    let path = shared_file_path(mod_id, file_name)?;
    let (status, body) = request(config, "GET", &path, None)?;

    match status {
        200 => Ok(Some(body)),
        404 => Ok(None),
        _ => bail!("Rai Pal returned status {status} when reading shared file"),
    }
}

pub fn write_shared_file(
    config: &Config,
    mod_id: &str,
    file_name: &str,
    contents: &str,
) -> Result<()> {
    let path = shared_file_path(mod_id, file_name)?;
    let (status, _) = request(config, "PUT", &path, Some(contents))?;

    if status != 200 {
        bail!("Rai Pal returned status {status} when writing shared file");
    }

    Ok(())
}

fn shared_file_path(mod_id: &str, file_name: &str) -> Result<String> {
    let query = serde_urlencoded::to_string(SharedFileQuery { mod_id, file_name })?;
    Ok(format!("/shared-file?{query}"))
}

fn request(config: &Config, method: &str, path: &str, body: Option<&str>) -> Result<(u16, String)> {
    for port in config.rai_pal_port_start..=config.rai_pal_port_end {
        let Ok(check) = http_request(&config.rai_pal_host, port, "GET", "/check", None) else {
            continue;
        };
        let (status, check_body) = parse_response(&check);
        if status != 200 || check_body.trim() != "RAI PAL" {
            continue;
        }

        let response = http_request(&config.rai_pal_host, port, method, path, body)?;
        return Ok(parse_response(&response));
    }

    Err(anyhow!(
        "could not find Rai Pal's user socket on ports {}..={}",
        config.rai_pal_port_start,
        config.rai_pal_port_end
    ))
}

fn http_request(
    host: &str,
    port: u16,
    method: &str,
    path: &str,
    body: Option<&str>,
) -> Result<Vec<u8>> {
    let address = (host, port)
        .to_socket_addrs()?
        .next()
        .ok_or_else(|| anyhow!("could not resolve {host}:{port}"))?;

    let mut stream = TcpStream::connect_timeout(&address, CONNECT_TIMEOUT)?;
    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;

    let body_length = body.map_or(0, str::len);
    let headers = format!(
        "{method} {path} HTTP/1.1\r\nHost: {host}\r\nContent-Length: {body_length}\r\nConnection: close\r\n\r\n"
    );
    let mut request = headers.into_bytes();
    if let Some(body) = body {
        request.extend_from_slice(body.as_bytes());
    }

    stream.write_all(&request)?;

    let mut response = Vec::new();
    stream.read_to_end(&mut response)?;
    Ok(response)
}

fn parse_response(response: &[u8]) -> (u16, String) {
    let header_end = response.windows(4).position(|window| window == b"\r\n\r\n");
    let (headers, body) = header_end.map_or((response, &[][..]), |end| {
        (&response[..end], &response[end + 4..])
    });

    let headers = String::from_utf8_lossy(headers);
    let status = headers
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse().ok())
        .unwrap_or(0);

    (status, String::from_utf8_lossy(body).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_status_and_body() {
        let response = b"HTTP/1.1 200 OK\r\nContent-Length: 7\r\nConnection: close\r\n\r\nRAI PAL";
        assert_eq!(parse_response(response), (200, "RAI PAL".to_string()));
    }

    #[test]
    fn parses_empty_body() {
        let response = b"HTTP/1.1 401 Unauthorized\r\n\r\n";
        assert_eq!(parse_response(response), (401, String::new()));
    }

    #[test]
    fn handles_garbage() {
        assert_eq!(parse_response(b"not http"), (0, String::new()));
    }
}
