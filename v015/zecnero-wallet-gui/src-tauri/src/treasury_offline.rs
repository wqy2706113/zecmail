//! Local custody utility. Only the public, canonical address can go to stdout.
//! No IPC, network, external recipient, signing, wallet file or transaction input.
#[cfg(windows)]
#[allow(dead_code)]
mod crashlog;
#[cfg(windows)]
#[allow(dead_code)]
mod private_storage;
#[cfg(windows)]
mod treasury_dialog;
#[cfg(windows)]
mod local {
    use crate::private_storage;
    use crate::treasury_dialog::{self, Passwords};
    use std::{
        fs::{self, OpenOptions},
        io::Write,
        path::{Path, PathBuf},
        ptr::{null, null_mut},
    };
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{
            CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
        },
    };
    use zeroize::Zeroize;
    include!("community/treasury_keys.rs");
    const ANCHOR: &str = include_str!("community/official_treasury.txt");
    const LOCKED: &str = "无法验证本机密钥。请保留原始文件，核对 Windows 账号和本机备份。";
    const EXISTS: &str = "金库目录已存在，禁止覆盖。";
    const DIR: &str = "ZecMail-Official-Treasury";
    const SET: &str = "mainnet-2of3";
    struct Member {
        pw: Zeroizing<String>,
        share: String,
    }
    impl Member {
        fn pack(&self) -> R<Zeroizing<Vec<u8>>> {
            if self.pw.len() != 64 || !self.share.starts_with(PREFIX) {
                return Err(LOCKED.into());
            }
            let mut v = Zeroizing::new(Vec::with_capacity(64 + self.share.len()));
            v.extend_from_slice(self.pw.as_bytes());
            v.extend_from_slice(self.share.as_bytes());
            dpapi(&mut v, true)
        }
        fn unpack(mut raw: Vec<u8>, index: usize) -> R<Self> {
            let v = dpapi(&mut raw, false)?;
            if v.len() <= 64 {
                return Err(LOCKED.into());
            }
            let pw = Zeroizing::new(String::from_utf8(v[..64].to_vec()).map_err(err)?);
            let share = String::from_utf8(v[64..].to_vec()).map_err(err)?;
            let (k, _, _) = open(&pw, &share)?;
            if *k.identifier() != participant(index as u16) {
                return Err(LOCKED.into());
            }
            Ok(Self { pw, share })
        }
    }
    // Scope = CurrentUser. Never enable CRYPTPROTECT_LOCAL_MACHINE.
    fn dpapi(data: &mut [u8], protect: bool) -> R<Zeroizing<Vec<u8>>> {
        if data.is_empty() || data.len() > 16384 {
            return Err(LOCKED.into());
        }
        let input = CRYPT_INTEGER_BLOB {
            cbData: data.len() as u32,
            pbData: data.as_mut_ptr(),
        };
        let mut result = CRYPT_INTEGER_BLOB::default();
        // SAFETY: data lives for the call. DPAPI allocates the output; zero and
        // release it with LocalFree after copying into a zeroizing allocation.
        unsafe {
            let ok = if protect {
                CryptProtectData(
                    &input,
                    null(),
                    null(),
                    null(),
                    null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut result,
                )
            } else {
                CryptUnprotectData(
                    &input,
                    null_mut(),
                    null(),
                    null(),
                    null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut result,
                )
            };
            if ok == 0 || result.pbData.is_null() {
                return Err(LOCKED.into());
            }
            let out = std::slice::from_raw_parts_mut(result.pbData, result.cbData as usize);
            let v = Zeroizing::new(out.to_vec());
            out.zeroize();
            LocalFree(result.pbData.cast());
            Ok(v)
        }
    }
    fn put(path: &Path, data: &[u8]) -> R<()> {
        let mut f = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(path)
            .map_err(err)?;
        f.write_all(data).map_err(err)?;
        f.sync_all().map_err(err)?;
        drop(f);
        private_storage::check(path, false).map_err(err)
    }
    fn read(path: &Path) -> R<Vec<u8>> {
        private_storage::check(path, false).map_err(err)?;
        if path.metadata().map_err(err)?.len() > 16384 {
            return Err(LOCKED.into());
        }
        fs::read(path).map_err(err)
    }
    fn canonical(a: &str) -> bool {
        a.starts_with("nu1")
            && a.len() <= 256
            && zecnero_wallet::shield::orchard_receiver(MAIN, a)
                .is_ok_and(|x| encode_orchard_only(MAIN, &x) == a)
    }
    fn path(d: &Path, i: usize) -> PathBuf {
        d.join(format!("signer-{i}.dpapi"))
    }
    fn member(d: &Path, i: usize) -> R<Member> {
        Member::unpack(read(&path(d, i))?, i)
    }
    fn check_pair(a: &Member, b: &Member, ids: [u16; 2]) -> R<String> {
        let p = restore(
            [a.share.clone(), b.share.clone()],
            [a.pw.to_string(), b.pw.to_string()],
        )?;
        let addr = p.address();
        if !canonical(&addr)
            || p.participants != ids
            || p.keys.len() != 2
            || p.public.verifying_shares().len() != 3
        {
            return Err(LOCKED.into());
        }
        Ok(addr)
    }
    fn check_three(m: &[Member]) -> R<String> {
        if m.len() != 3 {
            return Err(LOCKED.into());
        }
        let address = check_pair(&m[0], &m[1], [1, 2])?;
        if check_pair(&m[0], &m[2], [1, 3])? != address
            || check_pair(&m[1], &m[2], [2, 3])? != address
        {
            return Err(LOCKED.into());
        }
        Ok(address)
    }
    fn all(d: &Path) -> R<Vec<Member>> {
        (1..=3).map(|i| member(d, i)).collect()
    }
    fn safe_dir(dir: &Path) -> R<()> {
        private_storage::check(dir, true).map_err(err)
    }
    fn verify(d: &Path, anchor: &str) -> R<String> {
        safe_dir(d)?;
        let address = check_three(&all(d)?)?;
        if read(&d.join("PUBLIC-ADDRESS.txt"))? != address.as_bytes()
            || (!anchor.is_empty() && anchor != address)
        {
            return Err(LOCKED.into());
        }
        Ok(address)
    }
    fn initialize(parent: &Path) -> R<String> {
        safe_dir(parent)?;
        let d = parent.join(SET);
        if d.try_exists().map_err(err)? {
            return Err(EXISTS.into());
        }
        let pw: [Zeroizing<String>; 3] = std::array::from_fn(|_| {
            let mut bytes = Zeroizing::new([0u8; 32]);
            OsRng.fill_bytes(&mut *bytes);
            Zeroizing::new(hex::encode(&*bytes))
        });
        let shares = create(std::array::from_fn(|i| pw[i].to_string()))?;
        let m: Vec<_> = pw
            .into_iter()
            .zip(shares)
            .map(|(pw, share)| Member { pw, share })
            .collect();
        let addr = check_three(&m)?;
        let mut wrapped = vec![];
        for (i, slot) in m.iter().enumerate() {
            let sealed = slot.pack()?;
            let confirm = Member::unpack(sealed.to_vec(), i + 1)?;
            if confirm.share != slot.share || confirm.pw != slot.pw {
                return Err(LOCKED.into());
            }
            wrapped.push(sealed);
        }
        drop(m);
        // Single-writer, no replacement or auto-regeneration on error.
        fs::create_dir(&d).map_err(|_| EXISTS.to_string())?;
        safe_dir(&d)?;
        for (n, b) in wrapped.iter().enumerate() {
            put(&path(&d, n + 1), b)?;
        }
        if check_three(&all(&d)?)? != addr {
            return Err(LOCKED.into());
        }
        put(&d.join("PUBLIC-ADDRESS.txt"), addr.as_bytes())?;
        verify(&d, &addr)
    }
    fn rewrap(m: &Member, pw: &str, address: &str, i: usize) -> R<Member> {
        let (k, p, f) = open(&m.pw, &m.share)?;
        if *k.identifier() != participant(i as u16)
            || encode_orchard_only(MAIN, &f.address_at(0u32, Scope::External)) != address
        {
            return Err(LOCKED.into());
        }
        let share = seal(pw, &k, &p, &f)?;
        let (key, public, fvk) = open(pw, &share)?;
        if key != k || p != public || fvk.to_bytes() != f.to_bytes() {
            return Err(LOCKED.into());
        }
        Ok(Member {
            pw: Zeroizing::new(pw.to_owned()),
            share,
        })
    }
    const STORAGE: &str = "无法创建或读回备份。请检查磁盘空间和文件夹权限，保留原始文件。";
    const CHECK: &str = "备份未通过读回验证。请勿使用本次副本，原始份额未改动。";

    fn export(
        parent: &Path,
        d: &Path,
        address: &str,
        ask: impl FnOnce(&str, &[usize]) -> R<Option<Passwords>>,
    ) -> R<Option<(PathBuf, usize)>> {
        safe_dir(parent)?;
        // Allow 2-of-3 recovery even if one local file was lost.
        safe_dir(d)?;
        if !canonical(address) {
            return Err(LOCKED.into());
        }
        let present: Vec<_> = (1..=3)
            .filter_map(|i| {
                member(d, i)
                    .ok()
                    .filter(|m| {
                        open(&m.pw, &m.share).is_ok_and(|(_, _, f)| {
                            encode_orchard_only(MAIN, &f.address_at(0u32, Scope::External))
                                == address
                        })
                    })
                    .map(|m| (i, m))
            })
            .collect();
        if present.len() < 2 {
            return Err(LOCKED.into());
        }
        for (pos, (i, a)) in present.iter().enumerate() {
            for (j, b) in &present[pos + 1..] {
                if check_pair(a, b, [*i as u16, *j as u16]).map_err(|_| LOCKED)? != address {
                    return Err(LOCKED.into());
                }
            }
        }
        let ids: Vec<_> = present.iter().map(|(i, _)| *i).collect();
        let Some(passwords) = ask(address, &ids)? else {
            return Ok(None);
        };
        if passwords.len() != ids.len() {
            return Err("密码份数不符，未导出。".into());
        }
        println!("正在加密并逐对验证备份，请稍候。");
        let mut out: Vec<(usize, Member)> = vec![];
        for ((i, m), pw) in present.iter().zip(passwords) {
            if !treasury_dialog::valid(&pw) || out.iter().any(|(_, s)| s.pw == pw) {
                return Err("请为各份额设置不同的有效密码。".into());
            }
            let copy =
                rewrap(m, &pw, address, *i).map_err(|_| "份额重新加密或验证失败，未写入备份。")?;
            out.push((*i, copy));
        }
        let dest = parent.join(format!("offline-export-{:016x}", OsRng.next_u64()));
        fs::create_dir(&dest).map_err(|_| STORAGE)?;
        safe_dir(&dest).map_err(|_| STORAGE)?;
        for (i, s) in &mut out {
            let p = dest.join(format!("ZMT1-MAINNET-share-{i}.txt"));
            put(&p, s.share.as_bytes()).map_err(|_| STORAGE)?;
            s.share = String::from_utf8(read(&p).map_err(|_| STORAGE)?).map_err(|_| CHECK)?;
        }
        for (idx, (i, a)) in out.iter().enumerate() {
            for (j, b) in out.iter().skip(idx + 1) {
                if check_pair(a, b, [*i as u16, *j as u16]).map_err(|_| CHECK)? != address {
                    return Err(CHECK.into());
                }
            }
        }
        // Only a completely verified set gets its final public address file.
        put(&dest.join("PUBLIC-ADDRESS.txt"), address.as_bytes()).map_err(|_| STORAGE)?;
        Ok(Some((dest, out.len())))
    }
    pub fn run(arg: Option<&str>) -> R<()> {
        let dir = dirs::data_local_dir().ok_or(LOCKED)?.join(DIR);
        let d = dir.join(SET);
        let address = ANCHOR.trim();
        match arg {
            Some("--initialize-community-mainnet") if address.is_empty() => {
                private_storage::create_private_root(&dir).map_err(err)?;
                let a = initialize(&dir)?;
                println!("Verified all three independent pairings from disk.\n{a}");
            }
            Some("--verify") => {
                safe_dir(&dir)?;
                let a = verify(&d, address)?;
                println!("Verified 1+2, 1+3, 2+3.\n{a}");
            }
            None if !address.is_empty() => {
                println!("ZecMail 官方金库 · 离线导出 R2\n正在核验本机份额。请仅在弹出的密码框内设置备份密码。");
                match export(&dir, &d, address, treasury_dialog::ask)? {
                    Some((dest, count)) => {
                        let note = if count == 3 {
                            "三种两两组合均已通过验证。"
                        } else {
                            "仅有两份可用，已验证这一组。请立即分开保管。"
                        };
                        let msg = format!("导出并验证成功，共 {count} 份。{note}\n\n{}\n\n请把各份额和密码分开离线保管。原本机加密文件仍有效。",dest.display());
                        println!("{msg}");
                        treasury_dialog::notice(&msg, false);
                    }
                    None => println!("已取消，未写入备份。"),
                }
            }
            _ => return Err("本工具只支持本机离线备份。不会替换已有金库。".into()),
        }
        Ok(())
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn native_dialog_through_verified_files_and_partial_recovery() {
            use crate::treasury_dialog::tests::{cancel, example, submit};
            // Never use the real custody directory, even when the test binary
            // contains a compiled public receiver. All files are synthetic.
            let tmp =
                std::env::temp_dir().join(format!("ZecMail-test-export-{:016x}", OsRng.next_u64()));
            assert!(!tmp.try_exists().unwrap());
            private_storage::create_private_root(&tmp).unwrap();
            let dir = tmp.join(SET);
            let address = initialize(&tmp).unwrap();
            assert!(address != ANCHOR.trim());
            let originals = [1, 2, 3].map(|i| read(&path(&dir, i)).unwrap());
            assert!(export(&tmp, &dir, &address, cancel).unwrap().is_none());
            assert!(export(&tmp, &dir, &address, |_, _| Ok(Some(vec![
                Zeroizing::new(
                    example(1)
                );
                3
            ])))
            .is_err());
            assert!(export(&tmp, &dir, "invalid", |_, _| panic!()).is_err());
            assert_eq!(fs::read_dir(&tmp).unwrap().count(), 1);

            let (dest, n) = export(&tmp, &dir, &address, submit).unwrap().unwrap();
            assert_eq!(n, 3);
            assert_eq!(fs::read_dir(&dest).unwrap().count(), 4);
            assert!(read(&dest.join("PUBLIC-ADDRESS.txt")).unwrap() == address.as_bytes());
            let file = |p: &Path, i: usize| p.join(format!("ZMT1-MAINNET-share-{i}.txt"));
            let back: Vec<_> = (1..=3)
                .map(|i| {
                    assert!(read(&path(&dir, i)).unwrap() == originals[i - 1]);
                    let share = String::from_utf8(read(&file(&dest, i)).unwrap()).unwrap();
                    assert!(share.starts_with(PREFIX));
                    assert!(!share.contains(&example(i)));
                    assert!(open(&example(i % 3 + 1), &share).is_err());
                    Member {
                        pw: Zeroizing::new(example(i)),
                        share,
                    }
                })
                .collect();
            assert!(check_three(&back).unwrap() == address);
            assert!(verify(&dir, &address).unwrap() == address);
            assert!(put(&file(&dest, 1), b"blocked").is_err());

            // Losing slot 2 must preserve the other slot numbers on disk.
            fs::remove_file(path(&dir, 2)).unwrap();
            let (partial, n) = export(&tmp, &dir, &address, submit).unwrap().unwrap();
            assert_ne!(partial, dest);
            assert_eq!(n, 2);
            assert_eq!(fs::read_dir(&partial).unwrap().count(), 3);
            assert!(!file(&partial, 2).exists());
            let pair = [1, 3].map(|i| Member {
                pw: Zeroizing::new(example(i)),
                share: String::from_utf8(read(&file(&partial, i)).unwrap()).unwrap(),
            });
            assert!(check_pair(&pair[0], &pair[1], [1, 3]).unwrap() == address);
            fs::remove_file(path(&dir, 1)).unwrap();
            assert!(export(&tmp, &dir, &address, |_, _| panic!()).is_err());
            assert_eq!(fs::read_dir(&tmp).unwrap().count(), 3);
            fs::remove_file(path(&dir, 3)).unwrap();
            for i in 1..=3 {
                fs::remove_file(file(&dest, i)).unwrap();
                if i != 2 {
                    fs::remove_file(file(&partial, i)).unwrap();
                }
            }
            for p in [partial, dest, dir] {
                fs::remove_file(p.join("PUBLIC-ADDRESS.txt")).unwrap();
                fs::remove_dir(p).unwrap();
            }
            fs::remove_dir(tmp).unwrap();
        }
        #[test]
        fn local_protection_round_trip_and_no_overwrite() {
            let tmp =
                std::env::temp_dir().join(format!("ZecMail-temporary-{:016x}", OsRng.next_u64()));
            private_storage::create_private_root(&tmp).unwrap();
            let address = initialize(&tmp).unwrap();
            assert!(canonical(&address));
            let dir = tmp.join(SET);
            assert!(initialize(&tmp).is_err());
            assert!(verify(&dir, "wrong").is_err());
            let mut a = all(&dir).unwrap();
            for (i, m) in a.iter_mut().enumerate() {
                let mut raw = read(&path(&dir, i + 1)).unwrap();
                assert!(!raw.windows(64).any(|s| s == m.pw.as_bytes()));
                assert!(!raw.windows(PREFIX.len()).any(|s| s == PREFIX.as_bytes()));
                raw[50] ^= 1;
                assert!(Member::unpack(raw, i + 1).is_err());
                *m = rewrap(
                    m,
                    &format!("offline sample passphrase #{i}"),
                    &address,
                    i + 1,
                )
                .unwrap();
            }
            assert!(check_three(&a).unwrap() == address);
            assert!(check_pair(&a[0], &a[0], [1, 1]).is_err());
            for n in 1..=3 {
                fs::remove_file(path(&dir, n)).unwrap();
            }
            fs::remove_file(dir.join("PUBLIC-ADDRESS.txt")).unwrap();
            fs::remove_dir(&dir).unwrap();
            fs::remove_dir(&tmp).unwrap();
        }
    }
}
#[cfg(windows)]
fn main() {
    std::panic::set_hook(Box::new(|_| {
        eprintln!("本机金库操作已停止。请勿覆盖原文件。")
    }));
    let arg = std::env::args_os().nth(1);
    let res = local::run(arg.as_ref().map(|a| a.to_str().unwrap_or("invalid")));
    if let Err(e) = &res {
        eprintln!("{e}");
        if arg.is_none() {
            treasury_dialog::notice(e, true);
        }
    }
    if res.is_err() {
        std::process::exit(1)
    }
}
#[cfg(not(windows))]
fn main() {
    eprintln!("Windows only");
    std::process::exit(1)
}
