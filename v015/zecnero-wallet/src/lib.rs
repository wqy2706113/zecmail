//! Zecnero wallet: transparent, Sapling and Orchard, with keys, scanning and signing on this computer.
//! See API.md for the stable public API.

pub mod error;
pub mod exchange;
pub mod keys;
pub mod mail_identity;
pub mod mail_message;
pub mod multisig;
pub mod orchard_pool;
pub mod params;
pub mod rpc;
pub mod sapling;
pub mod shield;
pub mod signmessage;
pub mod storage;
pub mod sync;
pub mod tx;
pub mod viewkey;
pub mod wallet;

pub use error::{Result, WalletError};
pub use keys::SeedPhrase;
pub use params::{Network, COINBASE_MATURITY, ZECNERO_BRANCH_ID};
pub use rpc::{Health, NodeMode, RpcConfig, PUBLIC_NODE_URL};
pub use shield::Pool;
pub use sync::{send_gate, NodeView, SyncJob, SyncOutcome, WalletSyncState};
pub use tx::FEE_CAP;
pub use viewkey::{ViewScope, ViewingKeyExport};
pub use wallet::{
    birthday_at, default_wallet_path, is_synced, is_synced_mode, node_status, AddressInfo, AddressKind, Balance, HistoryEntry, NodeStatus, Payment,
    SendPreview, SentTransaction, SignedTransaction, SplitPreview, SyncReport, Wallet, Zatoshis, BIRTHDAY_MARGIN_SECS,
    MAX_RECIPIENTS,
};

pub const ZATS_PER_ZMR: u64 = 100_000_000;

/// "1.23450000"
pub fn format_zmr(z: u64) -> String {
    format!("{}.{:08}", z / ZATS_PER_ZMR, z % ZATS_PER_ZMR)
}

/// Parses a ZMR decimal amount (at most 8 decimals) into zatoshis. No floats.
pub fn parse_zmr(s: &str) -> Result<u64> {
    let s = s.trim();
    let bad = || WalletError::InvalidAmount(s.to_string());
    let (int, frac) = match s.split_once('.') {
        Some((i, f)) => (i, f),
        None => (s, ""),
    };
    if (int.is_empty() && frac.is_empty())
        || frac.len() > 8
        || !int.chars().all(|c| c.is_ascii_digit())
        || !frac.chars().all(|c| c.is_ascii_digit())
    {
        return Err(bad());
    }
    let i: u64 = if int.is_empty() { 0 } else { int.parse().map_err(|_| bad())? };
    let f: u64 = if frac.is_empty() { 0 } else { format!("{frac:0<8}").parse().map_err(|_| bad())? };
    let z = i.checked_mul(ZATS_PER_ZMR).and_then(|v| v.checked_add(f)).ok_or_else(bad)?;
    // 21M ZMR supply cap.
    if z > 21_000_000 * ZATS_PER_ZMR {
        return Err(bad());
    }
    Ok(z)
}

/// Unix seconds at midnight UTC of a `YYYY-MM-DD` date, for a birthday given as the day a
/// wallet was made (see [`birthday_at`]). API v4.8.
pub fn parse_date(s: &str) -> Option<u64> {
    let mut parts = s.trim().split('-');
    let (y, m, d) = (parts.next()?, parts.next()?, parts.next()?);
    let digits = |p: &str, n: usize| p.len() == n && p.bytes().all(|b| b.is_ascii_digit());
    if parts.next().is_some() || !digits(y, 4) || !digits(m, 2) || !digits(d, 2) {
        return None;
    }
    let (y, m, d): (i64, i64, i64) = (y.parse().ok()?, m.parse().ok()?, d.parse().ok()?);
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let days_in_month = match m {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    if !(1..=12).contains(&m) || d < 1 || d > days_in_month {
        return None;
    }
    // Days from 1970-01-01 (days-from-civil, H. Hinnant).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    u64::try_from((era * 146_097 + doe - 719_468) * 86_400).ok()
}

/// `s` without control characters (C0, DEL and C1), for text from the chain or a node (memos,
/// node error messages) that is shown or stored for display: in a terminal they can move the
/// cursor, clear the screen or start a line that looks like the wallet's own output. Tabs and
/// line breaks become spaces.
pub fn display_text(s: &str) -> String {
    s.chars()
        .filter_map(|c| match c {
            c if !c.is_control() => Some(c),
            c if c.is_whitespace() => Some(' '),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn display_text_drops_control_characters() {
        assert_eq!(
            display_text("a\u{1b}[2Jb\u{7}\u{9b}31mc\0\u{7f}"),
            "a[2Jb31mc"
        );
        assert_eq!(
            display_text("line 1\r\nline 2\tend\u{85}"),
            "line 1  line 2 end "
        );
        assert_eq!(display_text("Zecnero ✓ ünïcode"), "Zecnero ✓ ünïcode");
    }

    #[test]
    fn amounts() {
        assert_eq!(parse_zmr("1").unwrap(), 100_000_000);
        assert_eq!(parse_zmr("0.00000001").unwrap(), 1);
        assert_eq!(parse_zmr(".5").unwrap(), 50_000_000);
        assert_eq!(parse_zmr("6.25").unwrap(), 625_000_000);
        for b in ["", ".", "1.000000001", "-1", "1e3", "abc", "1,5", "30000000"] {
            assert!(parse_zmr(b).is_err(), "{b}");
        }
        assert_eq!(format_zmr(625_000_001), "6.25000001");
    }

    #[test]
    fn dates() {
        assert_eq!(parse_date("1970-01-01"), Some(0));
        assert_eq!(parse_date(" 2026-12-12 "), Some(1_797_033_600));
        assert_eq!(parse_date("2028-02-29"), Some(1_835_395_200));
        assert_eq!(parse_date("2000-03-01"), Some(951_868_800));
        let bad = "2026-12 2026-12-12-1 26-12-12 2026-1-5 2026/12/12 +026-12-12 2026-13-01 \
                   2026-00-10 2026-02-29 2100-02-29 2026-11-31 2026-12-00 1969-12-31";
        for b in bad.split_whitespace().chain([""]) {
            assert_eq!(parse_date(b), None, "{b}");
        }
    }
}

#[cfg(test)]
mod send_check {
    fn assert_send<T: Send>() {}
    #[test]
    fn wallet_is_send() {
        assert_send::<crate::Wallet>();
    }
}

pub mod mail_crypto;

pub mod mail_keys;

pub mod mail_outbox;

/// Let a caller independently read the exact transaction it is about to publish.
pub use zcash_primitives::transaction::Transaction as ReadTransaction;
pub fn read_signed_v5(raw: &[u8]) -> Option<ReadTransaction> {
    let mut bytes = raw;
    let tx = ReadTransaction::read(&mut bytes, zcash_protocol::consensus::BranchId::Nu6).ok()?;
    (bytes.is_empty() && tx.version() == params::TX_VERSION).then_some(tx)
}
