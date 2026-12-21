//! QR rendering for receive addresses, using the `qrcode` encoder.

use qrcode::{Color, EcLevel, QrCode};
use serde::Serialize;

/// Light modules around the symbol, as ISO/IEC 18004 requires.
const QUIET_ZONE: usize = 4;

#[derive(Serialize, Debug)]
pub struct Qr {
    /// Modules per side, quiet zone included.
    pub size: usize,
    /// Row-major, `'1'` = dark module.
    pub modules: String,
}

pub fn encode(data: &str) -> Result<Qr, String> {
    let code = QrCode::with_error_correction_level(data.as_bytes(), EcLevel::M)
        .map_err(|e| format!("QR encoding failed: {e}"))?;
    let inner = code.width();
    let colors = code.to_colors();
    let size = inner + 2 * QUIET_ZONE;
    let mut modules = String::with_capacity(size * size);
    for y in 0..size {
        for x in 0..size {
            let dark = (QUIET_ZONE..QUIET_ZONE + inner).contains(&x)
                && (QUIET_ZONE..QUIET_ZONE + inner).contains(&y)
                && colors[(y - QUIET_ZONE) * inner + (x - QUIET_ZONE)] == Color::Dark;
            modules.push(if dark { '1' } else { '0' });
        }
    }
    Ok(Qr { size, modules })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(qr: &Qr) -> String {
        const SCALE: usize = 6;
        let px = qr.size * SCALE;
        let bytes = qr.modules.as_bytes();
        let mut img = rqrr::PreparedImage::prepare_from_greyscale(px, px, |x, y| {
            if bytes[(y / SCALE) * qr.size + x / SCALE] == b'1' {
                0
            } else {
                255
            }
        });
        let grids = img.detect_grids();
        assert_eq!(grids.len(), 1, "exactly one QR symbol");
        grids[0].decode().expect("decodes").1
    }

    #[test]
    fn round_trips_transparent_addresses() {
        // Shapes of real Base58Check addresses; the encoder must reproduce
        // any string byte for byte.
        for s in [
            "nmTestAddressShape1234567890abcdefgh",
            "N1Abcdefghijkmnopqrstuvwxyz12345678",
            "tmXYZ",
        ] {
            let qr = encode(s).unwrap();
            assert_eq!(qr.modules.len(), qr.size * qr.size);
            assert_eq!(decode(&qr), s);
        }
    }

    #[test]
    fn has_quiet_zone() {
        let qr = encode("nm1").unwrap();
        let b = qr.modules.as_bytes();
        for i in 0..qr.size {
            for j in 0..QUIET_ZONE {
                assert_eq!(b[j * qr.size + i], b'0');
                assert_eq!(b[i * qr.size + j], b'0');
                assert_eq!(b[(qr.size - 1 - j) * qr.size + i], b'0');
                assert_eq!(b[i * qr.size + qr.size - 1 - j], b'0');
            }
        }
    }
}
