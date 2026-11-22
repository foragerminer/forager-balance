//! `forager-balance`: print the on-chain balance of payout addresses.
//!
//! WARNING: every address you pass is sent to the public explorer named in its output row. Use it
//! only for addresses you are willing to show that explorer, together with your IP address.

use std::process::ExitCode;

use forager_balance::{balance, chain, Balance, Error, CHAINS, UNSUPPORTED};

const USAGE: &str = "\
forager-balance: read the on-chain balance of payout addresses through public explorers.

Usage:
  forager-balance <coin> <address>...     one coin, one or more addresses
  forager-balance --env <file>            every `NAME=address` line; the coin is the last `_` part
                                          of NAME (REBENCH_WALLET_EVR -> evr)
  forager-balance --list                  the coins and the explorer each one asks
Options:
  --json                                  one JSON object per line

Every address is sent to the explorer named in its row, which also sees your IP address.
The balance is that explorer's answer. A CryptoNote address (xmr, zeph, sal) cannot be read
without its private view key, so this tool does not try.";

struct Row {
    coin: String,
    addr: String,
    result: Result<Balance, Error>,
}

/// `(coin, address)` pairs from an env-style file: `export NAME='addr'` or `NAME=addr`.
fn pairs_from_env(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.starts_with('#') {
                return None;
            }
            let line = line.strip_prefix("export ").unwrap_or(line);
            let (name, value) = line.split_once('=')?;
            let addr = value.trim().trim_matches(|c| c == '\'' || c == '"');
            let coin = name.trim().rsplit('_').next()?.to_ascii_lowercase();
            (!addr.is_empty()).then(|| (coin, addr.to_string()))
        })
        .collect()
}

fn json_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn print_row(row: &Row, as_json: bool) {
    let host = chain(&row.coin).map_or("-", |c| c.source.host());
    match (&row.result, as_json) {
        (Ok(b), false) => {
            let pending = if b.unconfirmed != 0 {
                format!("  (pending {})", Balance::format(b.unconfirmed, b.decimals))
            } else {
                String::new()
            };
            println!(
                "{:<5} {:<45} {:>24}{pending}  via {host}",
                row.coin,
                row.addr,
                Balance::format(b.confirmed as i128, b.decimals)
            );
        }
        (Err(e), false) => println!("{:<5} {:<45} {e}", row.coin, row.addr),
        (Ok(b), true) => println!(
            "{{\"coin\":{},\"address\":{},\"confirmed\":{},\"unconfirmed\":{},\"decimals\":{},\"source\":{}}}",
            json_string(&row.coin),
            json_string(&row.addr),
            json_string(&b.confirmed.to_string()),
            json_string(&b.unconfirmed.to_string()),
            b.decimals,
            json_string(host)
        ),
        (Err(e), true) => println!(
            "{{\"coin\":{},\"address\":{},\"error\":{}}}",
            json_string(&row.coin),
            json_string(&row.addr),
            json_string(&e.to_string())
        ),
    }
}

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let as_json = args.iter().any(|a| a == "--json");
    args.retain(|a| a != "--json");

    let pairs: Vec<(String, String)> = match args.first().map(String::as_str) {
        None | Some("-h" | "--help" | "help") => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Some("--list") => {
            for c in CHAINS {
                println!("{:<5} {:<10} {}", c.ticker, c.name, c.source.host());
            }
            for (t, why) in UNSUPPORTED {
                println!("{t:<5} {:<10} not readable: {why}", "-");
            }
            return ExitCode::SUCCESS;
        }
        Some("--env") => {
            let Some(path) = args.get(1) else {
                eprintln!("--env needs a file\n\n{USAGE}");
                return ExitCode::from(2);
            };
            match std::fs::read_to_string(path) {
                Ok(text) => pairs_from_env(&text),
                Err(e) => {
                    eprintln!("{path}: {e}");
                    return ExitCode::from(2);
                }
            }
        }
        Some(coin) if args.len() >= 2 => {
            let coin = coin.to_ascii_lowercase();
            args[1..]
                .iter()
                .map(|a| (coin.clone(), a.clone()))
                .collect()
        }
        Some(_) => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };

    let mut failed = false;
    for (coin, addr) in pairs {
        let result = balance(&coin, &addr);
        failed |= matches!(
            result,
            Err(Error::Network(_) | Error::Parse(_) | Error::BadAddress(_))
        );
        print_row(&Row { coin, addr, result }, as_json);
    }
    if failed {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_lines_map_the_last_name_part_to_the_coin() {
        let text = "# comment\nexport REBENCH_WALLET_EVR='EMWvu'\nREBENCH_WALLET_QTC=\"bc1q\"\n\
                    FORAGER_DEV_ZPOOL_COIN=LTC\nEMPTY_X=''\n";
        assert_eq!(
            pairs_from_env(text),
            vec![
                ("evr".to_string(), "EMWvu".to_string()),
                ("qtc".to_string(), "bc1q".to_string()),
                ("coin".to_string(), "LTC".to_string()),
            ]
        );
    }

    #[test]
    fn json_strings_escape_quotes_and_control_characters() {
        assert_eq!(json_string("a\"b\\c\n"), "\"a\\\"b\\\\c\\u000a\"");
    }
}
