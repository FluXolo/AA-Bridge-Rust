//! CarbitLink `ECP_PXC_MDNS_RESPOND` on TCP port `10930` (`CarHello.kt`).

use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

pub struct CarHello;

impl CarHello {
    pub const PORT: u16 = 10930;
    pub const REQUEST: i32 = 0x7000_0010;
    pub const ANSWER: i32 = 0x7000_0011;
    pub const CARBITLINK_PACKAGE: &'static str = "net.easyconn.carman.wws";

    pub fn packet(package_name: &str) -> Vec<u8> {
        let escaped_pkg =
            serde_json::to_string(package_name).unwrap_or_else(|_| "\"\"".to_string());
        let body = format!(r#"{{"phoneType":"Android","packageName":{escaped_pkg}}}"#);
        let total = (16 + body.len()) as i32;
        let mut out = Vec::with_capacity(total as usize);
        out.extend_from_slice(&Self::REQUEST.to_le_bytes());
        out.extend_from_slice(&total.to_le_bytes());
        out.extend_from_slice(&(Self::REQUEST ^ total).to_le_bytes());
        out.extend_from_slice(&0i32.to_le_bytes());
        out.extend_from_slice(body.as_bytes());
        out
    }

    pub fn answer_command(reply: &[u8], length: usize) -> Option<i32> {
        if length < 16 || reply.len() < 16 {
            return None;
        }
        Some(i32::from_le_bytes(reply[0..4].try_into().unwrap()))
    }

    pub fn send(host: &str, _local: Option<IpAddr>, package_name: &str, port: u16) -> bool {
        let packet = Self::packet(package_name);
        let Ok(mut addrs) = (host, port).to_socket_addrs() else {
            return false;
        };
        let Some(addr) = addrs.next() else {
            return false;
        };

        for _ in 0..10 {
            match connect_once(addr) {
                Ok(mut stream) => {
                    let _ = stream.set_read_timeout(Some(Duration::from_millis(5000)));
                    if stream.write_all(&packet).is_err() {
                        return false;
                    }
                    let mut reply = [0u8; 4096];
                    return match stream.read(&mut reply) {
                        Ok(n) => Self::answer_command(&reply, n) == Some(Self::ANSWER),
                        Err(_) => false,
                    };
                }
                Err(_) => {
                    std::thread::sleep(Duration::from_millis(1000));
                }
            }
        }
        false
    }
}

fn connect_once(addr: SocketAddr) -> std::io::Result<TcpStream> {
    TcpStream::connect_timeout(&addr, Duration::from_millis(3000))
}

#[cfg(test)]
mod tests {
    use super::CarHello;
    use std::net::TcpListener;
    use std::time::Instant;

    #[test]
    fn packet_matches_carbitlink_header() {
        let body = r#"{"phoneType":"Android","packageName":"io.github.fluxolo.rustaabridge"}"#;
        let p = CarHello::packet("io.github.fluxolo.rustaabridge");
        assert_eq!(0x7000_0010, i32::from_le_bytes(p[0..4].try_into().unwrap()));
        assert_eq!(
            (16 + body.len()) as i32,
            i32::from_le_bytes(p[4..8].try_into().unwrap())
        );
        assert_eq!(
            0x7000_0010 ^ (16 + body.len() as i32),
            i32::from_le_bytes(p[8..12].try_into().unwrap())
        );
        assert_eq!(0, i32::from_le_bytes(p[12..16].try_into().unwrap()));
        assert_eq!(body, std::str::from_utf8(&p[16..]).unwrap());
    }

    #[test]
    fn answer_command_reads_the_header() {
        let reply = [
            0x11, 0, 0, 0x70, 0x10, 0, 0, 0, 0x01, 0, 0, 0x70, 0, 0, 0, 0,
        ];
        assert_eq!(Some(0x7000_0011), CarHello::answer_command(&reply, 16));
        assert_eq!(None, CarHello::answer_command(&reply, 15));
    }

    #[test]
    fn silent_car_fails_fast_so_fallback_can_run() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let _accepted = listener.accept();
            std::thread::sleep(std::time::Duration::from_secs(6));
        });
        let start = Instant::now();
        assert!(!CarHello::send(
            "127.0.0.1",
            None,
            "io.github.fluxolo.rustaabridge",
            port
        ));
        assert!(start.elapsed().as_millis() < 8_000);
    }
}
