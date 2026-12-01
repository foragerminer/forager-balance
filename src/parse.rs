//! Parsers for each explorer's answer. Pure functions over the response body, so the formats are
//! tested offline against recorded answers.

use serde_json::Value;

use crate::Error;

fn json(body: &str) -> Result<Value, Error> {
    serde_json::from_str(body).map_err(|e| Error::Parse(format!("not JSON ({e})")))
}

fn uint(v: &Value, what: &str) -> Result<u128, Error> {
    match v {
        Value::Number(n) => n.as_u64().map(u128::from),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
    .ok_or_else(|| Error::Parse(format!("{what} is not a non-negative integer")))
}

fn sint(v: &Value, what: &str) -> Result<i128, Error> {
    match v {
        Value::Number(n) => n.as_i64().map(i128::from),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
    .ok_or_else(|| Error::Parse(format!("{what} is not an integer")))
}

/// Esplora `GET /address/{addr}`: funded minus spent, for the chain and for the mempool.
pub(crate) fn esplora(body: &str) -> Result<(u128, i128), Error> {
    let v = json(body)?;
    let side = |k: &str| -> Result<(u128, u128), Error> {
        let s = &v[k];
        Ok((
            uint(&s["funded_txo_sum"], k)?,
            uint(&s["spent_txo_sum"], k)?,
        ))
    };
    let (cf, cs) = side("chain_stats")?;
    let (mf, ms) = side("mempool_stats")?;
    let confirmed = cf
        .checked_sub(cs)
        .ok_or_else(|| Error::Parse("chain_stats spends more than it funds".into()))?;
    Ok((confirmed, mf as i128 - ms as i128))
}

/// Blockbook `GET /api/v2/address/{addr}`: `balance` and `unconfirmedBalance` as decimal strings.
pub(crate) fn blockbook(body: &str) -> Result<(u128, i128), Error> {
    let v = json(body)?;
    Ok((
        uint(&v["balance"], "balance")?,
        sint(&v["unconfirmedBalance"], "unconfirmedBalance")?,
    ))
}

/// Insight `GET /addr/{addr}/balance`: a bare integer in base units.
pub(crate) fn insight(body: &str) -> Result<u128, Error> {
    body.trim()
        .parse()
        .map_err(|_| Error::Parse(format!("expected an integer, got `{}`", body.trim())))
}

/// Ergo explorer `GET /api/v1/addresses/{addr}/balance/total`: confirmed and unconfirmed nanoErgs.
pub(crate) fn ergo(body: &str) -> Result<(u128, i128), Error> {
    let v = json(body)?;
    let confirmed = uint(&v["confirmed"]["nanoErgs"], "confirmed.nanoErgs")?;
    let pending = match &v["unconfirmed"]["nanoErgs"] {
        Value::Null => 0,
        n => sint(n, "unconfirmed.nanoErgs")?,
    };
    Ok((confirmed, pending))
}

/// Conflux JSON-RPC `cfx_getBalance`: a `0x` hex string of drip.
pub(crate) fn conflux(body: &str) -> Result<u128, Error> {
    let v = json(body)?;
    if let Some(err) = v.get("error") {
        return Err(Error::Parse(format!("rpc error {err}")));
    }
    let hex = v["result"]
        .as_str()
        .and_then(|s| s.strip_prefix("0x"))
        .ok_or_else(|| Error::Parse("result is not a 0x hex string".into()))?;
    u128::from_str_radix(hex, 16).map_err(|_| Error::Parse(format!("bad hex `{hex}`")))
}

/// QRL explorer `GET /api/a/{addr}`: `state.balance` in shor, a decimal string. An address the
/// explorer refuses answers `{"found":false,"message":...}`.
pub(crate) fn qrl(body: &str) -> Result<u128, Error> {
    let v = json(body)?;
    if v["found"] == Value::Bool(false) {
        let why = v["message"].as_str().unwrap_or("address not found");
        return Err(Error::Parse(why.to_string()));
    }
    uint(&v["state"]["balance"], "state.balance")
}

#[cfg(test)]
mod tests {
    use super::*;

    // Answers recorded from the live sources on 2026-11-22, trimmed to the fields read.

    #[test]
    fn esplora_subtracts_spent_from_funded_on_both_sides() {
        let body = r#"{"address":"bc1qpa7g","chain_stats":{"funded_txo_count":1,
            "funded_txo_sum":13767331,"spent_txo_count":0,"spent_txo_sum":0,"tx_count":1},
            "mempool_stats":{"funded_txo_count":0,"funded_txo_sum":0,"spent_txo_count":1,
            "spent_txo_sum":13767331,"tx_count":1}}"#;
        assert_eq!(esplora(body).unwrap(), (13_767_331, -13_767_331));
    }

    #[test]
    fn blockbook_reads_decimal_strings() {
        let body = r#"{"address":"RG7c","balance":"0","totalReceived":"0","totalSent":"0",
            "unconfirmedBalance":"-5","unconfirmedTxs":0,"txs":0}"#;
        assert_eq!(blockbook(body).unwrap(), (0, -5));
    }

    #[test]
    fn insight_reads_a_bare_integer() {
        assert_eq!(insight("0").unwrap(), 0);
        assert_eq!(insight("301891109\n").unwrap(), 301_891_109);
        assert!(insight("<html>").is_err());
    }

    #[test]
    fn ergo_reads_confirmed_and_unconfirmed_nanoergs() {
        let body = r#"{"confirmed":{"nanoErgs":1500000000,"tokens":[]},
            "unconfirmed":{"nanoErgs":0,"tokens":[]}}"#;
        assert_eq!(ergo(body).unwrap(), (1_500_000_000, 0));
    }

    #[test]
    fn conflux_reads_hex_drip_and_surfaces_rpc_errors() {
        assert_eq!(
            conflux(r#"{"jsonrpc":"2.0","result":"0x0","id":1}"#).unwrap(),
            0
        );
        assert_eq!(
            conflux(r#"{"jsonrpc":"2.0","result":"0xde0b6b3a7640000","id":1}"#).unwrap(),
            1_000_000_000_000_000_000
        );
        assert!(conflux(r#"{"jsonrpc":"2.0","error":{"code":-32602},"id":1}"#).is_err());
    }

    #[test]
    fn qrl_reads_the_shor_string_and_surfaces_a_refused_address() {
        // Shapes recorded 2026-12-01 from explorer.theqrl.org, trimmed. The second balance is
        // synthetic: no funded address was found to record.
        let body = r#"{"state":{"address":"Q0106","balance":"0","nonce":"0"},"isMultisig":false}"#;
        assert_eq!(qrl(body).unwrap(), 0);
        let body = r#"{"state":{"address":"Q0106","balance":"1250000000000"}}"#;
        assert_eq!(qrl(body).unwrap(), 1_250_000_000_000);
        let refused = r#"{"found":false,"message":"Invalid QRL address","code":3000}"#;
        assert!(matches!(qrl(refused), Err(Error::Parse(m)) if m == "Invalid QRL address"));
    }

    #[test]
    fn an_html_error_page_is_a_parse_error_not_a_zero() {
        assert!(matches!(esplora("<!DOCTYPE html>"), Err(Error::Parse(_))));
    }
}
