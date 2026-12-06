use std::net::{SocketAddr, ToSocketAddrs};
use std::time::Duration;

use anyhow::{Result, anyhow};

const DEFAULT_RAI_PAL_HOST: &str = "127.0.0.1";
const DEFAULT_RAI_PAL_PORT_START: u16 = 43950;
const DEFAULT_RAI_PAL_PORT_END: u16 = 43960;

#[derive(Clone, Debug)]
pub struct Config {
    pub game_name: String,
    pub rai_pal_host: String,
    pub rai_pal_port_start: u16,
    pub rai_pal_port_end: u16,
}

impl Config {
    pub fn new(rai_pal_host: Option<&str>) -> Self {
        Self {
            game_name: crate::game_id::game_id(),
            rai_pal_host: rai_pal_host
                .filter(|host| !host.trim().is_empty())
                .unwrap_or(DEFAULT_RAI_PAL_HOST)
                .trim()
                .to_string(),
            rai_pal_port_start: DEFAULT_RAI_PAL_PORT_START,
            rai_pal_port_end: DEFAULT_RAI_PAL_PORT_END,
        }
    }

    pub fn server(&self) -> String {
        crate::global_settings::server()
    }

    pub fn server_socket_addr(&self) -> Result<SocketAddr> {
        let server = self.server();
        server
            .to_socket_addrs()
            .map_err(|err| anyhow!("could not resolve {server}: {err}"))?
            .next()
            .ok_or_else(|| anyhow!("could not resolve {server}"))
    }
}

pub const CONNECT_TIMEOUT: Duration = Duration::from_millis(3000);
pub const IO_TIMEOUT: Duration = Duration::from_millis(3000);
