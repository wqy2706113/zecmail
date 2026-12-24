// ZecMail v0.1.0
// ZMAIL1 experimental memo framing protocol.
// Framing only: authentication must be added before broadcast.

pub const MAGIC: &str = "ZMAIL1";
pub const MEMO_LIMIT: usize = 512;
pub const HEADER_SIZE: usize = 46;
pub const PAYLOAD_LIMIT: usize = MEMO_LIMIT - HEADER_SIZE;
pub const MESSAGE_LIMIT: usize = 4096;
pub const MAX_PARTS: usize = 16;

fn wire_limit(message: &str) -> usize {
    if message.starts_with(zecnero_wallet::wallet::HPKE_PREFIX) {
        zecnero_wallet::wallet::HPKE_WIRE_LIMIT
    } else {
        MESSAGE_LIMIT
    }
}

fn valid_id(id: &str) -> bool {
    id.len() == 32
        && id.bytes().all(|b| {
            b.is_ascii_digit() || (b'a'..=b'f').contains(&b)
        })
}

pub fn split_message(
    id: &str,
    message: &str,
) -> Result<Vec<String>, String> {
    if !valid_id(id) {
        return Err("Invalid message ID".into());
    }

    if message.is_empty() || message.len() > wire_limit(message) {
        return Err("Invalid message size".into());
    }

    let mut chunks = Vec::new();
    let mut start = 0;

    while start < message.len() {
        let mut end =
            (start + PAYLOAD_LIMIT).min(message.len());

        while !message.is_char_boundary(end) {
            end -= 1;
        }

        chunks.push(&message[start..end]);
        start = end;
    }

    let total = chunks.len();

    if total > MAX_PARTS {
        return Err("Too many fragments".into());
    }

    Ok(chunks
        .iter()
        .enumerate()
        .map(|(index, chunk)| {
            format!(
                "{}:{}:{:02x}:{:02x}:{}",
                MAGIC, id, index, total, chunk
            )
        })
        .collect())
}

pub fn join_message(
    frames: &[String],
) -> Result<String, String> {
    if frames.is_empty() || frames.len() > MAX_PARTS {
        return Err("Invalid fragment count".into());
    }

    let mut message_id: Option<&str> = None;
    let mut expected_total: Option<usize> = None;
    let mut parts = vec![None; MAX_PARTS];

    for frame in frames {
        if frame.len() > MEMO_LIMIT {
            return Err("Memo too large".into());
        }

        let fields: Vec<&str> =
            frame.splitn(5, ':').collect();

        if fields.len() != 5
            || fields[0] != MAGIC
            || !valid_id(fields[1])
            || fields[2].len() != 2
            || fields[3].len() != 2
            || fields[4].is_empty()
        {
            return Err("Invalid ZMAIL1 frame".into());
        }

        let index = usize::from_str_radix(fields[2], 16)
            .map_err(|_| "Invalid fragment index")?;

        let total = usize::from_str_radix(fields[3], 16)
            .map_err(|_| "Invalid fragment total")?;

        if total == 0 || total > MAX_PARTS || index >= total {
            return Err("Invalid fragment range".into());
        }

        if let Some(id) = message_id {
            if id != fields[1] {
                return Err("Mixed message IDs".into());
            }
        }

        if let Some(n) = expected_total {
            if n != total {
                return Err("Inconsistent fragment total".into());
            }
        }

        message_id = Some(fields[1]);
        expected_total = Some(total);

        if parts[index].is_some() {
            return Err("Duplicate fragment".into());
        }

        parts[index] = Some(fields[4]);
    }

    let total = expected_total.ok_or("Missing total")?;
    let mut message = String::new();

    for part in parts.iter().take(total) {
        message.push_str(
            part.ok_or("Missing fragment")?
        );
    }

    if message.len() > wire_limit(&message) {
        return Err("Message too large".into());
    }

    Ok(message)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str =
        "0123456789abcdef0123456789abcdef";

    #[test]
    fn short_message() {
        let text = "Hello ZecMail!";
        let frames = split_message(ID, text).unwrap();

        assert_eq!(frames.len(), 1);
        assert_eq!(join_message(&frames).unwrap(), text);
    }

    #[test]
    fn chinese_message() {
        let text = "你好，欢迎使用链上加密邮箱。".repeat(50);
        let frames = split_message(ID, &text).unwrap();

        assert!(frames.len() > 1);
        assert!(frames.iter().all(|f| f.len() <= 512));
        assert_eq!(join_message(&frames).unwrap(), text);
    }

    #[test]
    fn unordered_fragments() {
        let text = "ZecMail ".repeat(200);
        let mut frames = split_message(ID, &text).unwrap();

        frames.reverse();

        assert_eq!(join_message(&frames).unwrap(), text);
    }

    #[test]
    fn reject_duplicate() {
        let mut frames =
            split_message(ID, "Test").unwrap();

        frames.push(frames[0].clone());

        assert!(join_message(&frames).is_err());
    }

    #[test]
    fn reject_missing() {
        let text = "A".repeat(1000);
        let mut frames = split_message(ID, &text).unwrap();

        frames.pop();

        assert!(join_message(&frames).is_err());
    }

    #[test]
    fn reject_oversized() {
        let text = "A".repeat(MESSAGE_LIMIT + 1);
        assert!(split_message(ID, &text).is_err());
    }

    #[test]
    fn hpke_outer_limit_covers_base64_but_never_extends_legacy_mail() {
        let max = zecnero_wallet::wallet::HPKE_WIRE_LIMIT;
        let wire = format!("HPKE2.{}", "a".repeat(max-6));
        let mut frames = split_message(ID, &wire).unwrap();
        assert!(frames.len() <= 16 && frames.iter().all(|s| s.len() <= 512));
        frames.reverse();
        assert_eq!(join_message(&frames).unwrap(), wire);
        assert!(split_message(ID, &format!("{wire}a")).is_err());
        assert!(split_message(ID, &"a".repeat(max)).is_err());
    }
}
