//! A minimal ElectrumX client: one TLS connection, newline-delimited JSON-RPC, two calls.
//!
//! The certificate is checked against the Mozilla root set like any HTTPS request. A server with a
//! self-signed certificate is refused rather than trusted.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::time::Duration;

use rustls::pki_types::ServerName;
use serde_json::{json, Value};

use crate::Error;

const PORT: u16 = 50002;

fn tls_config() -> Arc<rustls::ClientConfig> {
    let roots = rustls::RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    Arc::new(
        rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .expect("ring supports the default TLS versions")
            .with_root_certificates(roots)
            .with_no_client_auth(),
    )
}

struct Conn {
    stream: rustls::StreamOwned<rustls::ClientConnection, TcpStream>,
    next_id: u64,
}

impl Conn {
    fn open(host: &str, timeout: Duration) -> Result<Conn, Error> {
        let addr = (host, PORT)
            .to_socket_addrs()
            .map_err(|e| Error::Network(format!("{host}: {e}")))?
            .next()
            .ok_or_else(|| Error::Network(format!("{host}: no address")))?;
        let tcp = TcpStream::connect_timeout(&addr, timeout)
            .map_err(|e| Error::Network(format!("{host}: {e}")))?;
        tcp.set_read_timeout(Some(timeout)).ok();
        tcp.set_write_timeout(Some(timeout)).ok();
        let name = ServerName::try_from(host.to_string())
            .map_err(|e| Error::Network(format!("{host}: {e}")))?;
        let tls = rustls::ClientConnection::new(tls_config(), name)
            .map_err(|e| Error::Network(format!("{host}: {e}")))?;
        let mut conn = Conn {
            stream: rustls::StreamOwned::new(tls, tcp),
            next_id: 0,
        };
        conn.call("server.version", json!(["forager-balance", "1.4"]))?;
        Ok(conn)
    }

    fn call(&mut self, method: &str, params: Value) -> Result<Value, Error> {
        self.next_id += 1;
        let req = json!({"jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params});
        let mut line = req.to_string();
        line.push('\n');
        self.stream
            .write_all(line.as_bytes())
            .map_err(|e| Error::Network(e.to_string()))?;
        let mut reply = String::new();
        BufReader::new(&mut self.stream)
            .read_line(&mut reply)
            .map_err(|e| Error::Network(e.to_string()))?;
        let v: Value =
            serde_json::from_str(&reply).map_err(|e| Error::Parse(format!("not JSON ({e})")))?;
        if let Some(err) = v.get("error").filter(|e| !e.is_null()) {
            return Err(Error::Parse(format!("{method}: {err}")));
        }
        Ok(v["result"].clone())
    }
}

/// `(confirmed, unconfirmed)` base units for a script hash, from the first server that answers.
pub(crate) fn balance(
    hosts: &[&str],
    scripthash: &str,
    timeout: Duration,
) -> Result<(u128, i128), Error> {
    let mut last = Error::Network("no server listed".into());
    for host in hosts {
        match Conn::open(host, timeout)
            .and_then(|mut c| c.call("blockchain.scripthash.get_balance", json!([scripthash])))
        {
            Ok(v) => return parse_balance(&v),
            Err(e) => last = e,
        }
    }
    Err(last)
}

fn parse_balance(v: &Value) -> Result<(u128, i128), Error> {
    let confirmed = v["confirmed"]
        .as_u64()
        .ok_or_else(|| Error::Parse("confirmed is not an integer".into()))?;
    let unconfirmed = v["unconfirmed"]
        .as_i64()
        .ok_or_else(|| Error::Parse("unconfirmed is not an integer".into()))?;
    Ok((u128::from(confirmed), i128::from(unconfirmed)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_balance_reads_confirmed_and_a_negative_pending_spend() {
        // Recorded from electrum1-mainnet.evrmorecoin.org on 2026-11-22.
        let v = json!({"confirmed": 50_347_303_999u64, "unconfirmed": -325_000});
        assert_eq!(parse_balance(&v).unwrap(), (50_347_303_999, -325_000));
    }
}
