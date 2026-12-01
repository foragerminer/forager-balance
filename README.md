# forager-balance

Read the on-chain balance of a payout address through a public explorer.

```console
$ forager-balance evr EMWvuZQuAE1AMh9jtFATh6cT73YcuVP3C7
evr   EMWvuZQuAE1AMh9jtFATh6cT73YcuVP3C7              503.46978999  via electrum1-mainnet.evrmorecoin.org

$ forager-balance --env addresses.env      # every NAME=address line; the coin is NAME's last `_` part
$ forager-balance --list                   # the coins and the explorer each one asks
$ forager-balance --json qtc bc1q...       # one JSON object per line
```

## What it sends, and to whom

**Every address you pass goes to the explorer named in its output row, and that explorer also sees
your IP address.** Use the tool only for addresses you are willing to show it. The balance is that
explorer's answer, not a full node's.

| Coin | Source |
|---|---|
| `btc` | Esplora, blockstream.info |
| `ltc` | Esplora, litecoinspace.org |
| `qtc` (Qubitcoin) | Esplora, explorer-api.superquantum.io |
| `mewc` | Esplora, explorer.mewccrypto.com |
| `rvn` | Blockbook, blockbook.ravencoin.org |
| `firo` | Insight, explorer.firo.org |
| `evr` | ElectrumX over TLS, electrum1/2-mainnet.evrmorecoin.org |
| `erg` | Ergo explorer API, api.ergoplatform.com |
| `cfx` | Conflux JSON-RPC, main.confluxrpc.com |
| `qrl` | QRL explorer API, explorer.theqrl.org |

The tool does not try these, and says why:

- `xmr`, `zeph`, `sal`: a CryptoNote address hides its outputs, so a balance needs the private view
  key and a chain scan.
- `epic`: Mimblewimble has no public address balances.
- `scash`: scash.tv runs with its API disabled.
- `pearl` (`prl`), `quan`, `nock`, `wart`: no public explorer API found yet.

An address is checked against the coin's own format before anything is sent. A Ravencoin address
on Evrmore, or a Litecoin address on Bitcoin, stops with `bad address` and no request.

## Relation to forager-wallet

[`forager-wallet`](https://github.com/foragerminer/forager-wallet) generates keys and is offline by
construction: its `deny.toml` bans every socket, HTTP and TLS crate. This crate is the network half,
kept in its own repository so that guarantee stays checkable from the wallet's dependency list
alone. It holds no key and generates nothing. It depends on `forager-addr` from the wallet
repository for address parsing.

## Build

```sh
cargo install forager-balance --locked   # from crates.io
cargo build --release                    # from a checkout
cargo deny --locked check                # supply-chain gate
```

The TLS stack uses `ring`, which compiles C and assembly.

## License

Apache-2.0. See `LICENSE` and `NOTICE`.
