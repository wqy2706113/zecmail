//! Local read position for the verified community feed. Nothing here is
//! broadcast. The watermark lives in the account's encrypted chain index.
use super::{Vault, LOCKED};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use zsocial::Event;

fn caption(e: &Event) -> &str {
    if e.kind == "post" {
        if let Some((board, body)) = e
            .text
            .strip_prefix("#ZecMail/")
            .and_then(|s| s.split_once('\n'))
        {
            if matches!(
                board,
                "frequency" | "deep-web" | "ghost-files" | "cypherpunk" | "midnight"
            ) {
                return body;
            }
        }
    }
    &e.text
}

// A reply to a hidden, deleted or still missing parent is not visible.
// Cache ancestry decisions and reject cycles without recursing.
pub(super) fn visible_thread<'a>(
    mut id: &'a str,
    rows: &HashMap<&'a str, &'a Event>,
    cache: &mut HashMap<&'a str, bool>,
) -> bool {
    let mut path = Vec::new();
    let visible = loop {
        if let Some(known) = cache.get(id) {
            break *known;
        }
        let Some(row) = rows.get(id) else { break false };
        if row.kind != "reply" {
            break true;
        }
        cache.insert(id, false);
        path.push(id);
        id = row.target.as_str();
    };
    for key in path {
        cache.insert(key, visible);
    }
    visible
}

impl Vault {
    pub(super) fn unread_count(&self) -> u8 {
        let index = &self.chain;
        let Some(seen) = index
            .read_through
            .filter(|h| index.enabled && *h < index.height())
        else {
            return 0;
        };
        let candidates = || {
            index.entries.iter().filter(|r| {
                r.height.is_some_and(|h| h > seen && h <= index.height())
                    && r.event.author != self.me
                    && matches!(r.event.kind.as_str(), "post" | "reply")
            })
        };
        if candidates().next().is_none() {
            return 0;
        }
        let rows = self.visible_posts();
        let mut cache = HashMap::new();
        candidates()
            .filter(|r| visible_thread(&r.event.id, &rows, &mut cache))
            .take(99)
            .count() as u8
    }

    // The background public image reader follows the same visibility
    // rules as the unread badge, including mute words and removed parents.
    pub(super) fn visible_posts(&self) -> HashMap<&str, &Event> {
        let index = &self.chain;
        let d = &self.data;
        let deleted: HashSet<_> = index
            .entries
            .iter()
            .filter(|r| r.event.kind == "delete")
            .map(|r| (r.event.target.as_str(), r.event.author.as_str()))
            .collect();
        let muted: Vec<_> = d
            .filters
            .iter()
            .map(|k| k.trim().to_lowercase())
            .filter(|k| !k.is_empty())
            .collect();
        index
            .entries
            .iter()
            .filter(|r| r.height.is_some())
            .filter_map(|r| {
                let e = &r.event;
                if !matches!(e.kind.as_str(), "post" | "reply" | "repost")
                    || d.blocked.contains(&e.author)
                    || d.reports.contains_key(&e.id)
                    || deleted.contains(&(e.id.as_str(), e.author.as_str()))
                {
                    return None;
                }
                let text = caption(e);
                if e.kind == "post" && text.trim().is_empty() && e.media.is_empty() {
                    return None;
                }
                if !muted.is_empty() {
                    let body = text.to_lowercase();
                    if muted.iter().any(|word| body.contains(word)) {
                        return None;
                    }
                }
                Some((e.id.as_str(), e))
            })
            .collect()
    }

    pub(super) fn unread_status(&self) -> Value {
        json!({"count":self.unread_count(),"height":self.chain.height(),"me":self.me,"network":self.network})
    }

    pub(super) fn mark_read(
        &mut self,
        height: u32,
        me: &str,
        network: &str,
    ) -> Result<Value, String> {
        if self.me != me
            || self.network != network
            || !self.chain.enabled
            || height > self.chain.height()
        {
            return Err(LOCKED.into());
        }
        // Never clear a block that arrived after the click or move backwards
        // when a previous WebView finishes its request late.
        if height > self.chain.read_through.unwrap_or(0) {
            let old = self.chain.read_through.replace(height);
            if let Err(e) = self.save_index(&self.chain) {
                self.chain.read_through = old;
                return Err(e);
            }
        }
        Ok(self.unread_status())
    }
}
