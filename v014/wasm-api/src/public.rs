//! Stateless reader of the public community channel. It takes block bytes
//! directly and never opens a wallet or reads or changes its session.
use serde::Deserialize;
use serde_json::{json, Value};
use wasm_bindgen::prelude::wasm_bindgen;
use zecnero_wallet::shield::MAX_TX_BYTES;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input<'a> {
    height: u32,
    raw: &'a str,
    hash: Option<&'a str>,
    previous: Option<&'a str>,
}

fn read(request: &str) -> Result<Value, String> {
    const MAX_HEX: usize = MAX_TX_BYTES as usize * 2;
    if request.len() > MAX_HEX + 1024 {
        return Err("Public block request too large".into());
    }
    let Input {
        height,
        raw,
        hash,
        previous,
    } = serde_json::from_str(request).map_err(|_| "Invalid public block request")?;
    if !(1..500_000_000).contains(&height) || !(284..=MAX_HEX).contains(&raw.len()) {
        return Err("Invalid block height or size".into());
    }
    let bytes = hex::decode(raw).map_err(|_| "Invalid block hex")?;
    let (header, count, rows) = zecnero_wallet::public::read_block(height, &bytes)?;
    if hash.is_some_and(|s| s != header.hash) || previous.is_some_and(|s| s != header.prev_hash) {
        return Err("Block hash or parent does not match the chain".into());
    }
    let mut events = Vec::with_capacity(rows.len());
    for (txid, event) in rows {
        let mut row = serde_json::to_value(event).map_err(|_| "Invalid public event")?;
        row["height"] = json!(height);
        row["txid"] = json!(txid);
        row["included"] = json!(header.time);
        events.push(row);
    }
    Ok(
        json!({"height":height, "hash":header.hash, "previous":header.prev_hash,
        "time":header.time, "tx_count":count, "events":events}),
    )
}

/// Supply known hashes when available. The caller must check adjacent hash
/// links and anchor each batch to a trusted chain before displaying results.
#[wasm_bindgen]
pub fn read_block(request: &str) -> String {
    match read(request) {
        Ok(result) => json!({"ok":true,"result":result}),
        Err(error) => json!({"ok":false,"error":error}),
    }
    .to_string()
}
