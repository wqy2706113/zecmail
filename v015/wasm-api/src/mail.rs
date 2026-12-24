use super::*;

impl Session {
    fn card(&self) -> Result<IdentityCard> {
        mail_identity::create_card(
            &self.mailseed,
            self.disk
                .alias
                .as_deref()
                .ok_or("Create a ZecMail identity first")?,
            "mainnet",
            &self.address,
        )
    }
    pub(crate) fn identity(&self) -> Result<Value> {
        if self.disk.alias.is_none() {
            return Ok(Value::Null);
        }
        let card = self.card()?;
        let fingerprint = mail_identity::verify_card(&card)?;
        let encoded = serde_json::to_string(&card).map_err(|_| "Cannot encode identity")?;
        Ok(
            json!({"alias":card.payload.alias,"address":self.address,"fingerprint":fingerprint,"card":encoded}),
        )
    }

    pub(crate) fn compose(&self, r: &Value) -> Result<(String, Vec<String>)> {
        let recipient = text(r, "to")?.trim();
        require(recipient.len() <= 8192, "Recipient too long")?;
        let address = if recipient.starts_with('{') {
            let card: IdentityCard =
                serde_json::from_str(recipient).map_err(|_| "Invalid ZecMail identity card")?;
            mail_identity::verify_card(&card)?;
            require(card.payload.network == "mainnet", "Wrong identity network")?;
            card.payload.reply_address
        } else {
            recipient.to_owned()
        };
        let receiver = shield::orchard_receiver(NET, &address)
            .map_err(|_| "Expected an Orchard address or identity card")?;
        let to = orchard_pool::encode_orchard_only(NET, &receiver);
        let id = nonce()?;
        let payload = MailPayload {
            version: 1,
            hpke_recipient: None,
            id: id.clone(),
            sender: self.card()?,
            recipient: to.clone(),
            subject: text(r, "subject")?.into(),
            body: text(r, "body")?.into(),
        };
        let mail = mail_message::sign_mail(&self.mailseed, payload)?;
        mail_message::verify_mail(&mail)?;
        let encoded = serde_json::to_string(&mail).map_err(|_| "Cannot encode mail")?;
        Ok((to, protocol::split_message(&id, &encoded)?))
    }

    pub(crate) fn inbox(&self) -> Vec<Value> {
        type Group<'a> = (&'a str, String, String);
        let mut groups: BTreeMap<Group<'_>, (u32, Vec<String>)> = BTreeMap::new();
        for n in self
            .disk
            .scan
            .orchard_notes()
            .iter()
            .filter(|n| !n.internal)
        {
            let Ok(bytes) = hex::decode(&n.memo) else {
                continue;
            };
            let Ok(memo) = zcash_protocol::memo::MemoBytes::from_bytes(&bytes) else {
                continue;
            };
            let Ok(zcash_protocol::memo::Memo::Text(t)) =
                zcash_protocol::memo::Memo::try_from(memo)
            else {
                continue;
            };
            let frame: &str = &t;
            let Some(id) = frame
                .strip_prefix("ZMAIL1:")
                .and_then(|f| f.split_once(':').map(|p| p.0))
            else {
                continue;
            };
            if id.len() != 32 {
                continue;
            }
            let Ok(note) = n.note() else { continue };
            let receiver = orchard_pool::encode_orchard_only(NET, &note.recipient());
            let frames = &mut groups
                .entry((&n.txid, receiver, id.to_string()))
                .or_insert((n.height, vec![]))
                .1;
            if frames.len() <= protocol::MAX_PARTS {
                frames.push(frame.to_owned());
            }
        }
        let mut rows = vec![];
        for ((txid, address, id), (height, frames)) in groups {
            let Ok(raw) = protocol::join_message(&frames) else {
                continue;
            };
            let Ok(mail) = serde_json::from_str::<SignedMail>(&raw) else {
                continue;
            };
            let p = &mail.payload;
            let sender = &p.sender.payload;
            if p.id != id
                || p.recipient != address
                || sender.network != "mainnet"
                || shield::orchard_receiver(NET, &sender.reply_address).is_err()
            {
                continue;
            }
            let Ok(fingerprint) = mail_message::verify_mail(&mail) else {
                continue;
            };
            rows.push(
                json!({"txid":txid,"id":id,"height":height,"subject":p.subject,"body":p.body,
                "alias":sender.alias,"address":sender.reply_address,"fingerprint":fingerprint}),
            );
        }
        rows.sort_by_key(|t| std::cmp::Reverse(t["height"].as_u64()));
        rows
    }
}
