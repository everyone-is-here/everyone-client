// Rai Pal cannot reliably pass data into injected mods, so the local HTTP
// socket is the auth mechanism for the mod and the library.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use anyhow::{Result, anyhow, bail};

use crate::config::Config;

const CONNECT_TIMEOUT: Duration = Duration::from_millis(750);
const IO_TIMEOUT: Duration = Duration::from_millis(3000);

pub fn fetch(config: &Config) -> Result<String> {
    for port in config.rai_pal_port_start..=config.rai_pal_port_end {
        let Ok(check) = http_get(&config.rai_pal_host, port, "/check") else {
            continue;
        };
        let (status, body) = parse_response(&check);
        if status != 200 || body != "RAI PAL" {
            continue;
        }

        let token_response = http_get(&config.rai_pal_host, port, "/token")?;
        let (status, body) = parse_response(&token_response);
        if status != 200 {
            bail!("Rai Pal is not authenticated (status {status})");
        }
        if body.is_empty() {
            bail!("Rai Pal returned an empty auth token");
        }

        return Ok(body);
    }

    Err(anyhow!(
        "could not find Rai Pal's user socket on ports {}..={}",
        config.rai_pal_port_start,
        config.rai_pal_port_end
    ))
}

fn http_get(host: &str, port: u16, path: &str) -> Result<String> {
    let address = (host, port)
        .to_socket_addrs()?
        .next()
        .ok_or_else(|| anyhow!("could not resolve {host}:{port}"))?;

    let mut stream = TcpStream::connect_timeout(&address, CONNECT_TIMEOUT)?;
    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;

    let request = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes())?;

    let mut response = String::new();
    stream.read_to_string(&mut response)?;
    Ok(response)
}

fn parse_response(response: &str) -> (u16, String) {
    let (headers, body) = response
        .split_once("\r\n\r\n")
        .map_or((response, ""), |(headers, body)| (headers, body));

    let status = headers
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse().ok())
        .unwrap_or(0);

    (status, body.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_status_and_body() {
        let response = "HTTP/1.1 200 OK\r\nContent-Length: 7\r\nConnection: close\r\n\r\nRAI PAL";
        assert_eq!(parse_response(response), (200, "RAI PAL".to_string()));
    }

    #[test]
    fn parses_empty_body() {
        let response = "HTTP/1.1 401 Unauthorized\r\n\r\n";
        assert_eq!(parse_response(response), (401, String::new()));
    }

    #[test]
    fn handles_garbage() {
        assert_eq!(parse_response("not http"), (0, String::new()));
    }
}
