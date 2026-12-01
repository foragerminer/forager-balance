//! Read the on-chain balance of a payout address through a public explorer.
//!
//! Each supported coin has one source in [`CHAINS`]: an Esplora, Blockbook or Insight explorer, the
//! Ergo explorer API, the Conflux JSON-RPC, the QRL explorer API, or an ElectrumX server. A query sends the address to
//! that source and to nobody else. The answer is the explorer's word: a balance read here proves
//! what the explorer says, not what a full node would say.
//!
//! Some coins cannot be read from an address alone. A CryptoNote address (Monero, Zephyr, Salvium)
//! hides its outputs, so only the private view key and a chain scan find them. [`UNSUPPORTED`]
//! names those coins and the reason, so a caller can say why rather than print zero.
//!
//! This crate holds no key and generates nothing. Key generation stays in `forager-wallet`, a
//! separate repository whose dependency list rules out any socket.

#![forbid(unsafe_code)]

mod electrum;
mod parse;

use std::fmt;
use std::time::Duration;

use forager_addr::{codec::base58, coins, Family, Verdict};
use sha2::{Digest, Sha256};

/// How long one request may take, connect and read together.
const TIMEOUT: Duration = Duration::from_secs(20);

/// Where a coin's balance is read.
#[derive(Debug, Clone, Copy)]
pub enum Source {
    /// An Esplora REST API: `GET {base}/address/{addr}`.
    Esplora(&'static str),
    /// A Blockbook API: `GET {base}/api/v2/address/{addr}?details=basic`.
    Blockbook(&'static str),
    /// An Insight API: `GET {base}/addr/{addr}/balance`, a bare integer in base units.
    Insight(&'static str),
    /// The Ergo explorer API: `GET {base}/api/v1/addresses/{addr}/balance/total`.
    Ergo(&'static str),
    /// A Conflux Core Space JSON-RPC endpoint: `cfx_getBalance`.
    ConfluxRpc(&'static str),
    /// ElectrumX servers over TLS on port 50002, tried in order, for a P2PKH address.
    Electrum(&'static [&'static str]),
    /// The QRL explorer API: `GET {base}/api/a/{addr}`, the balance in shor as a decimal string.
    Qrl(&'static str),
}

impl Source {
    /// The host a query goes to, for display. For ElectrumX, the first server.
    pub fn host(&self) -> &'static str {
        let url = match *self {
            Source::Esplora(u)
            | Source::Blockbook(u)
            | Source::Insight(u)
            | Source::Ergo(u)
            | Source::ConfluxRpc(u)
            | Source::Qrl(u) => u,
            Source::Electrum(hosts) => return hosts[0],
        };
        let rest = url.split_once("://").map_or(url, |(_, r)| r);
        rest.split('/').next().unwrap_or(rest)
    }
}

/// One coin this crate can read.
#[derive(Debug, Clone, Copy)]
pub struct Chain {
    /// Lower-case ticker, as in the `forager-addr` coin table where the coin has a row there.
    pub ticker: &'static str,
    pub name: &'static str,
    /// Decimal places of the base unit (satoshi-style units: 8; Ergo nanoErg and QRL shor: 9;
    /// Conflux drip: 18).
    pub decimals: u32,
    /// The address family a valid address for this coin parses as.
    pub family: Family,
    pub source: Source,
}

/// Every coin with a balance source. Each source was read live when its row was added.
pub const CHAINS: &[Chain] = &[
    Chain {
        ticker: "btc",
        name: "Bitcoin",
        decimals: 8,
        family: Family::SegwitV0,
        source: Source::Esplora("https://blockstream.info/api"),
    },
    Chain {
        ticker: "ltc",
        name: "Litecoin",
        decimals: 8,
        family: Family::SegwitV0,
        source: Source::Esplora("https://litecoinspace.org/api"),
    },
    // Qubitcoin is a Bitcoin Core fork that kept Bitcoin's `bc` bech32 prefix. It has no row in the
    // forager-addr table, which keys Bitcoin-format coins by their own parameters.
    Chain {
        ticker: "qtc",
        name: "Qubitcoin",
        decimals: 8,
        family: Family::SegwitV0,
        source: Source::Esplora("https://explorer-api.superquantum.io"),
    },
    Chain {
        ticker: "mewc",
        name: "Meowcoin",
        decimals: 8,
        family: Family::P2pkh,
        source: Source::Esplora("https://explorer.mewccrypto.com/api/v1"),
    },
    Chain {
        ticker: "rvn",
        name: "Ravencoin",
        decimals: 8,
        family: Family::P2pkh,
        source: Source::Blockbook("https://blockbook.ravencoin.org"),
    },
    Chain {
        ticker: "firo",
        name: "Firo",
        decimals: 8,
        family: Family::P2pkh,
        source: Source::Insight("https://explorer.firo.org/insight-api-zcoin"),
    },
    Chain {
        ticker: "evr",
        name: "Evrmore",
        decimals: 8,
        family: Family::P2pkh,
        source: Source::Electrum(&[
            "electrum1-mainnet.evrmorecoin.org",
            "electrum2-mainnet.evrmorecoin.org",
        ]),
    },
    Chain {
        ticker: "erg",
        name: "Ergo",
        decimals: 9,
        family: Family::Ergo,
        source: Source::Ergo("https://api.ergoplatform.com"),
    },
    Chain {
        ticker: "cfx",
        name: "Conflux",
        decimals: 18,
        family: Family::Conflux,
        source: Source::ConfluxRpc("https://main.confluxrpc.com"),
    },
    Chain {
        ticker: "qrl",
        name: "QRL",
        decimals: 9,
        family: Family::Qrl,
        source: Source::Qrl("https://explorer.theqrl.org"),
    },
];

/// Coins with no source, and why. A caller prints the reason instead of a balance.
pub const UNSUPPORTED: &[(&str, &str)] = &[
    (
        "xmr",
        "a CryptoNote address hides its outputs: reading it needs the private view key",
    ),
    (
        "zeph",
        "a CryptoNote address hides its outputs: reading it needs the private view key",
    ),
    (
        "sal",
        "a CryptoNote address hides its outputs: reading it needs the private view key",
    ),
    (
        "epic",
        "Epic Cash (Mimblewimble) has no public address balances",
    ),
    (
        "scash",
        "no public explorer API found (scash.tv runs with its API disabled)",
    ),
    ("pearl", "no public explorer API found"),
    ("quan", "no public explorer API found"),
    ("nock", "no public explorer API found"),
    ("wart", "no public explorer API found"),
];

/// Exchange tickers that differ from the forager-addr table's: `(alias, ticker)`.
const ALIASES: &[(&str, &str)] = &[("prl", "pearl")];

fn canonical(ticker: &str) -> &str {
    ALIASES
        .iter()
        .find(|(a, _)| a.eq_ignore_ascii_case(ticker))
        .map_or(ticker, |(_, t)| *t)
}

/// The [`Chain`] row for `ticker`, case-insensitive.
pub fn chain(ticker: &str) -> Option<&'static Chain> {
    let ticker = canonical(ticker);
    CHAINS
        .iter()
        .find(|c| c.ticker.eq_ignore_ascii_case(ticker))
}

/// The reason `ticker` cannot be read, when [`UNSUPPORTED`] lists it.
pub fn unsupported(ticker: &str) -> Option<&'static str> {
    let ticker = canonical(ticker);
    UNSUPPORTED
        .iter()
        .find(|(t, _)| t.eq_ignore_ascii_case(ticker))
        .map(|(_, r)| *r)
}

/// An address balance in base units.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Balance {
    /// Confirmed on-chain balance.
    pub confirmed: u128,
    /// Net change waiting in the mempool, negative while a spend is pending. Zero where the source
    /// reports no mempool figure (Insight, Ergo, Conflux).
    pub unconfirmed: i128,
    pub decimals: u32,
}

impl Balance {
    /// `amount` base units as a decimal string with every decimal place, e.g. `0.13767331`.
    pub fn format(amount: i128, decimals: u32) -> String {
        let sign = if amount < 0 { "-" } else { "" };
        let abs = amount.unsigned_abs();
        if decimals == 0 {
            return format!("{sign}{abs}");
        }
        let scale = 10u128.pow(decimals);
        format!(
            "{sign}{}.{:0width$}",
            abs / scale,
            abs % scale,
            width = decimals as usize
        )
    }
}

/// Why a query failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// No row in [`CHAINS`] or [`UNSUPPORTED`].
    UnknownCoin(String),
    /// Listed in [`UNSUPPORTED`], with the reason.
    Unsupported(&'static str),
    /// The address does not parse as the coin's family. Nothing was sent.
    BadAddress(String),
    /// The request failed or timed out.
    Network(String),
    /// The source answered something this crate cannot read.
    Parse(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::UnknownCoin(t) => write!(f, "no balance source for `{t}`"),
            Error::Unsupported(why) => write!(f, "not readable: {why}"),
            Error::BadAddress(why) => write!(f, "bad address: {why}"),
            Error::Network(why) => write!(f, "network: {why}"),
            Error::Parse(why) => write!(f, "unexpected answer: {why}"),
        }
    }
}

impl std::error::Error for Error {}

/// Check `addr` against `chain` without any network. For a P2PKH coin the version byte must be the
/// coin's own, because Ravencoin forks share a family and differ only there.
pub fn validate(chain: &Chain, addr: &str) -> Result<(), Error> {
    match forager_addr::check(addr, chain.family) {
        Verdict::Ok => {}
        Verdict::Mismatch { detected, .. } => {
            return Err(Error::BadAddress(format!(
                "{addr} is a {} address, not {}",
                forager_addr::family_name(detected),
                chain.name
            )))
        }
        _ => {
            return Err(Error::BadAddress(format!(
                "{addr} is not a {} address",
                chain.name
            )))
        }
    }
    let wrong = || Error::BadAddress(format!("{addr} is not a {} address", chain.name));
    let spec = coins::lookup(chain.ticker);
    // Qubitcoin has no forager-addr row; it kept Bitcoin's parameters.
    let params = spec.or_else(|| {
        (chain.ticker == "qtc")
            .then(|| coins::lookup("btc"))
            .flatten()
    });
    match chain.family {
        // Bech32 coins share the family and differ by prefix: the coin's own `hrp1`, or a legacy
        // P2PKH address under the coin's own version byte.
        Family::SegwitV0 => {
            let hrp = match params.map(|c| &c.params) {
                Some(coins::FamilyParams::SegwitV0 { hrp, .. }) => *hrp,
                _ => return Err(wrong()),
            };
            if addr.to_ascii_lowercase().starts_with(&format!("{hrp}1")) {
                return Ok(());
            }
            p2pkh_version_matches(addr, params.and_then(|c| c.params.p2pkh_parts()))
                .then_some(())
                .ok_or_else(wrong)
        }
        // Ravencoin forks share the family and differ by the version byte.
        Family::P2pkh => p2pkh_version_matches(addr, params.and_then(|c| c.params.p2pkh_parts()))
            .then_some(())
            .ok_or_else(wrong),
        _ => Ok(()),
    }
}

fn p2pkh_version_matches(addr: &str, parts: Option<(&'static [u8], u8)>) -> bool {
    match (parts, base58::decode_check(addr)) {
        (Some((version, _)), Some(payload)) => payload.starts_with(version),
        _ => false,
    }
}

/// The ElectrumX script hash of a base58 P2PKH address: SHA-256 of its output script, byte-reversed.
fn p2pkh_scripthash(addr: &str) -> Result<String, Error> {
    let payload = base58::decode_check(addr)
        .ok_or_else(|| Error::BadAddress(format!("{addr} fails its base58 checksum")))?;
    let pkh = payload
        .get(payload.len().saturating_sub(20)..)
        .filter(|h| h.len() == 20)
        .ok_or_else(|| Error::BadAddress(format!("{addr} is not a P2PKH address")))?;
    let mut script = vec![0x76, 0xa9, 0x14];
    script.extend_from_slice(pkh);
    script.extend_from_slice(&[0x88, 0xac]);
    let mut digest: Vec<u8> = Sha256::digest(&script).to_vec();
    digest.reverse();
    Ok(digest.iter().map(|b| format!("{b:02x}")).collect())
}

fn http_get(url: &str) -> Result<String, Error> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .user_agent("forager-balance")
        .build()
        .into();
    agent
        .get(url)
        .call()
        .map_err(|e| Error::Network(e.to_string()))?
        .body_mut()
        .read_to_string()
        .map_err(|e| Error::Network(e.to_string()))
}

fn http_post_json(url: &str, body: &str) -> Result<String, Error> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .user_agent("forager-balance")
        .build()
        .into();
    agent
        .post(url)
        .header("content-type", "application/json")
        .send(body)
        .map_err(|e| Error::Network(e.to_string()))?
        .body_mut()
        .read_to_string()
        .map_err(|e| Error::Network(e.to_string()))
}

/// Read the balance of `addr` on `ticker`'s chain. Validates the address first, so a malformed one
/// is never sent anywhere.
pub fn balance(ticker: &str, addr: &str) -> Result<Balance, Error> {
    let Some(chain) = chain(ticker) else {
        return Err(match unsupported(ticker) {
            Some(why) => Error::Unsupported(why),
            None => Error::UnknownCoin(ticker.to_string()),
        });
    };
    validate(chain, addr)?;
    let (confirmed, unconfirmed) = match chain.source {
        Source::Esplora(base) => parse::esplora(&http_get(&format!("{base}/address/{addr}"))?)?,
        Source::Blockbook(base) => parse::blockbook(&http_get(&format!(
            "{base}/api/v2/address/{addr}?details=basic"
        ))?)?,
        Source::Insight(base) => (
            parse::insight(&http_get(&format!("{base}/addr/{addr}/balance"))?)?,
            0,
        ),
        Source::Ergo(base) => parse::ergo(&http_get(&format!(
            "{base}/api/v1/addresses/{addr}/balance/total"
        ))?)?,
        Source::ConfluxRpc(url) => {
            let req = serde_json::json!({
                "jsonrpc": "2.0", "id": 1, "method": "cfx_getBalance",
                "params": [addr, "latest_state"],
            });
            (parse::conflux(&http_post_json(url, &req.to_string())?)?, 0)
        }
        Source::Qrl(base) => (parse::qrl(&http_get(&format!("{base}/api/a/{addr}"))?)?, 0),
        Source::Electrum(hosts) => {
            let sh = p2pkh_scripthash(addr)?;
            electrum::balance(hosts, &sh, TIMEOUT)?
        }
    };
    Ok(Balance {
        confirmed,
        unconfirmed,
        decimals: chain.decimals,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_chain_row_names_a_family_forager_addr_agrees_with() {
        for c in CHAINS {
            if let Some(spec) = coins::lookup(c.ticker) {
                assert_eq!(
                    spec.family(),
                    c.family,
                    "{}: family differs from forager-addr",
                    c.ticker
                );
            } else {
                assert_eq!(c.ticker, "qtc", "{} has no forager-addr row", c.ticker);
            }
            assert!(
                unsupported(c.ticker).is_none(),
                "{} is both supported and not",
                c.ticker
            );
        }
    }

    #[test]
    fn a_valid_address_of_each_chain_validates_and_a_sibling_coin_does_not() {
        let ok = [
            ("btc", "bc1qtg90mudsfk4n3jh5a2vhca3xqdenr88s0g32p7"),
            ("ltc", "ltc1q35qdtdqed8euare678g05w9vy86c54cu2r3sr3"),
            ("qtc", "bc1qnynv2aqzhh3xezfx7srlvh2ap4glpc9u5ufvc4"),
            ("mewc", "MNBrx7wUCS8haShzi76118zgCaiB8BL5cu"),
            ("rvn", "RG7cuoc583xdmxCfgi2AARszHSGaoZXTNq"),
            ("firo", "aKk4Ks5EtMiB4TCtwREYmWQz5JviubmAsd"),
            ("evr", "EMWvuZQuAE1AMh9jtFATh6cT73YcuVP3C7"),
            ("erg", "9fLF4gCHXdxVK2DY9ZDxFGDKUp8Go5jCyzh7ntbhDW3qkqZUffY"),
            ("cfx", "cfx:aand6erf56m5h4hr6w0w428v2nyg0pjag2y0esb94u"),
            (
                "qrl",
                "Q010600439f7f86cddf3a9325169595a11daf6f87eb6346730747ea4534b7e80089821c88da6eb4",
            ),
        ];
        for (t, a) in ok {
            assert_eq!(validate(chain(t).unwrap(), a), Ok(()), "{t} {a}");
        }
        // A Ravencoin address on Evrmore: same family, different version byte.
        assert!(matches!(
            validate(chain("evr").unwrap(), "RG7cuoc583xdmxCfgi2AARszHSGaoZXTNq"),
            Err(Error::BadAddress(_))
        ));
        // A Litecoin address on Bitcoin.
        assert!(validate(
            chain("btc").unwrap(),
            "ltc1q35qdtdqed8euare678g05w9vy86c54cu2r3sr3"
        )
        .is_err());
    }

    #[test]
    fn unsupported_and_unknown_coins_fail_before_any_request() {
        assert!(matches!(balance("xmr", "4"), Err(Error::Unsupported(_))));
        assert!(matches!(balance("nope", "x"), Err(Error::UnknownCoin(_))));
        assert!(matches!(balance("PRL", "x"), Err(Error::Unsupported(_))));
        assert!(matches!(
            balance("evr", "not-an-address"),
            Err(Error::BadAddress(_))
        ));
    }

    #[test]
    fn the_electrum_scripthash_matches_the_one_the_evrmore_server_answered_for() {
        // Read with an independent implementation (Python hashlib) and accepted by
        // electrum1-mainnet.evrmorecoin.org on 2026-11-22.
        assert_eq!(
            p2pkh_scripthash("EMWvuZQuAE1AMh9jtFATh6cT73YcuVP3C7").unwrap(),
            EVR_SCRIPTHASH
        );
    }

    const EVR_SCRIPTHASH: &str = "db4432664f744c2bc8979c1b18a1fbe14d08a19eb4b8d6dd37b7b83b4bde163e";

    #[test]
    fn amounts_format_with_every_decimal_place() {
        assert_eq!(Balance::format(13_767_331, 8), "0.13767331");
        assert_eq!(Balance::format(-13_767_331, 8), "-0.13767331");
        assert_eq!(Balance::format(50_347_303_999, 8), "503.47303999");
        assert_eq!(Balance::format(1, 18), "0.000000000000000001");
        assert_eq!(Balance::format(0, 9), "0.000000000");
    }

    #[test]
    fn source_host_is_the_bare_host_name() {
        assert_eq!(chain("btc").unwrap().source.host(), "blockstream.info");
        assert_eq!(
            chain("evr").unwrap().source.host(),
            "electrum1-mainnet.evrmorecoin.org"
        );
    }
}
