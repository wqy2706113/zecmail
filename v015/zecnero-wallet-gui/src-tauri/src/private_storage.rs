//! Windows desktop preflight. The wallet core creates its encrypted records,
//! lock, backup and atomic replacement files in the same directory. Require
//! private inheritance there, and also check files which may predate it.
//! Do not change ACLs on an existing, possibly shared user directory.
use std::{
    fs::{self, OpenOptions},
    io,
    os::windows::{
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
    ptr::{addr_of_mut, null_mut},
};

use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::{
        Authorization::{GetSecurityInfo, SE_FILE_OBJECT},
        EqualSid, GetAce, GetTokenInformation, IsWellKnownSid, TokenUser,
        WinBuiltinAdministratorsSid, WinLocalSystemSid, ACCESS_ALLOWED_ACE, ACE_HEADER,
        CONTAINER_INHERIT_ACE, DACL_SECURITY_INFORMATION, INHERIT_ONLY_ACE,
        NO_PROPAGATE_INHERIT_ACE, OBJECT_INHERIT_ACE, OWNER_SECURITY_INFORMATION, PSID,
        TOKEN_QUERY, TOKEN_USER,
    },
    Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_DIRECTORY,
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_READ_ATTRIBUTES, READ_CONTROL,
    },
    System::{
        SystemServices::{ACCESS_ALLOWED_ACE_TYPE, ACCESS_DENIED_ACE_TYPE},
        Threading::{GetCurrentProcess, OpenProcessToken},
    },
};

fn denied() -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, "Zecmail Masquerade needs a private folder with inheritable permissions for the current user. Shared folders, links and unsupported ACLs are refused.")
}

pub fn preflight() -> io::Result<()> {
    #[cfg(feature = "standalone-alpha")]
    if std::env::var_os("ZECNERO_GUI_CONFIG_DIR").is_none() {
        // Set these before the first log lookup or any Tauri/WebView thread.
        let root = dirs::data_local_dir()
            .ok_or_else(denied)?
            .join(if cfg!(feature = "treasury-admin") {
                "ZecMail-Treasury-Admin"
            } else {
                // Retain the existing alpha.5 user wallet on an in-place update.
                "ZecMail-Masquerade-Alpha5"
            });
        prepare_alpha_root(&root)?;
        std::env::set_var("ZECNERO_GUI_CONFIG_DIR", root.join("config"));
        std::env::set_var("ZECNERO_GUI_WALLET_DIR", root.join("wallets"));
        std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", root.join("webview"));
    }
    let logs = crate::crashlog::log_dir().ok_or_else(denied)?;
    let config = logs.parent().ok_or_else(denied)?;
    let wallets = std::env::var_os("ZECNERO_GUI_WALLET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| config.join("wallets"));
    prepare(config, &wallets)
}

/// Create the new profile with a protected DACL from the first instant. Some
/// LocalAppData folders also grant access to app containers. Do not inherit
/// those grants or change permissions on an existing profile.
#[cfg(any(feature = "standalone-alpha", test))]
pub(crate) fn prepare_alpha_root(root: &Path) -> io::Result<()> {
    create_private_root(root)?;
    let webview = root.join("webview");
    fs::create_dir_all(&webview)?;
    check(&webview, true)
}

#[cfg(any(feature = "standalone-alpha", test))]
pub(crate) fn create_private_root(root: &Path) -> io::Result<()> {
    use std::{
        ffi::{CStr, CString},
        os::windows::ffi::OsStrExt,
    };
    use windows_sys::Win32::{
        Security::{
            Authorization::{
                ConvertSidToStringSidA, ConvertStringSecurityDescriptorToSecurityDescriptorA,
                SDDL_REVISION_1,
            },
            SECURITY_ATTRIBUTES,
        },
        Storage::FileSystem::CreateDirectoryW,
    };
    if !root.is_absolute() {
        return Err(denied());
    }
    if !root.try_exists()? {
        let mut token_info = [0usize; 64];
        let sid = current_user(&mut token_info)?;
        let path: Vec<u16> = root.as_os_str().encode_wide().chain(Some(0)).collect();
        // SAFETY: sid points into token_info. The two conversion functions
        // allocate with LocalAlloc. Keep both allocations alive through use.
        unsafe {
            let mut sid_text = null_mut();
            if ConvertSidToStringSidA(sid, &mut sid_text) == 0 {
                return Err(io::Error::last_os_error());
            }
            let _sid_text = Descriptor(sid_text.cast());
            let user = CStr::from_ptr(sid_text.cast())
                .to_str()
                .map_err(|_| denied())?;
            let sddl = CString::new(format!(
                "D:P(A;OICI;FA;;;{user})(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)"
            ))
            .map_err(|_| denied())?;
            let mut descriptor = null_mut();
            if ConvertStringSecurityDescriptorToSecurityDescriptorA(
                sddl.as_ptr().cast(),
                SDDL_REVISION_1,
                &mut descriptor,
                null_mut(),
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            let _descriptor = Descriptor(descriptor);
            let attrs = SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: descriptor,
                bInheritHandle: 0,
            };
            if CreateDirectoryW(path.as_ptr(), &attrs) == 0 {
                let error = io::Error::last_os_error();
                if error.kind() != io::ErrorKind::AlreadyExists {
                    return Err(error);
                }
            }
        }
    }
    check(root, true)
}

/// The returned SID is valid while the caller keeps the buffer in place.
fn current_user(buffer: &mut [usize; 64]) -> io::Result<PSID> {
    // SAFETY: the token handle is owned and the buffer is pointer-aligned.
    unsafe {
        let mut raw = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut raw) == 0 {
            return Err(io::Error::last_os_error());
        }
        let token = OwnedHandle::from_raw_handle(raw);
        let mut size = 0;
        if GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            buffer.as_mut_ptr().cast(),
            std::mem::size_of_val(buffer) as u32,
            &mut size,
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok((*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid)
    }
}

pub(crate) fn prepare(config: &Path, wallets: &Path) -> io::Result<()> {
    // The containing directories must themselves be private. A writable
    // parent could otherwise allow another account to swap out a child.
    for dir in [config, &config.join("logs"), wallets] {
        if !dir.is_absolute() {
            return Err(denied());
        }
        let parent = dir.parent().ok_or_else(denied)?;
        fs::create_dir_all(parent)?;
        check(parent, true)?;
        fs::create_dir_all(dir)?;
        check(dir, true)?;
        for item in fs::read_dir(dir)? {
            let entry = item?;
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if (dir == config && name.starts_with("gui-settings.json"))
                || (dir == wallets && (name.contains(".wallet") || name.ends_with(".zmb")))
                || (dir == config.join("logs") && name.starts_with("gui.log"))
            {
                check(&entry.path(), false)?;
            }
        }
    }
    Ok(())
}

struct Descriptor(*mut std::ffi::c_void);
impl Drop for Descriptor {
    fn drop(&mut self) {
        // SAFETY: allocated by GetSecurityInfo, held until all ACE checks end.
        unsafe {
            LocalFree(self.0);
        }
    }
}

pub(crate) fn check(path: &Path, directory: bool) -> io::Result<()> {
    let file = OpenOptions::new()
        .access_mode(READ_CONTROL | FILE_READ_ATTRIBUTES)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    let handle = file.as_raw_handle();
    // SAFETY: OS APIs receive owned, live handles and writable output buffers.
    // The token buffer is pointer-aligned and the descriptor owns all returned
    // owner/ACL pointers. Only standard allow ACEs are cast to ACCESS_ALLOWED_ACE.
    unsafe {
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        if GetFileInformationByHandle(handle, &mut info) == 0 {
            return Err(io::Error::last_os_error());
        }
        if info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
            || (info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0) != directory
            || (!directory && info.nNumberOfLinks != 1)
        {
            return Err(denied());
        }

        let mut buffer = [0usize; 64];
        let user = current_user(&mut buffer)?;
        let (mut owner, mut acl, mut sd) = (null_mut(), null_mut(), null_mut());
        let rc = GetSecurityInfo(
            handle,
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            &mut owner,
            null_mut(),
            &mut acl,
            null_mut(),
            &mut sd,
        );
        if rc != 0 {
            return Err(io::Error::from_raw_os_error(rc as i32));
        }
        let _sd = Descriptor(sd);
        let trusted = |sid: PSID| {
            !sid.is_null()
                && (EqualSid(user, sid) != 0
                    || IsWellKnownSid(sid, WinLocalSystemSid) != 0
                    || IsWellKnownSid(sid, WinBuiltinAdministratorsSid) != 0)
        };
        if acl.is_null() || !trusted(owner) {
            return Err(denied());
        }
        let mut direct = false;
        let mut inherited_by_children = false;
        for i in 0..(*acl).AceCount {
            let mut ptr = null_mut();
            if GetAce(acl, i.into(), &mut ptr) == 0 || ptr.is_null() {
                return Err(denied());
            }
            let header = &*ptr.cast::<ACE_HEADER>();
            match u32::from(header.AceType) {
                ACCESS_DENIED_ACE_TYPE => continue,
                ACCESS_ALLOWED_ACE_TYPE => {}
                _ => return Err(denied()),
            }
            let sid = addr_of_mut!((*ptr.cast::<ACCESS_ALLOWED_ACE>()).SidStart).cast();
            if !trusted(sid) {
                return Err(denied());
            }
            if EqualSid(user, sid) != 0 {
                let flags = u32::from(header.AceFlags);
                direct |= flags & INHERIT_ONLY_ACE == 0;
                let both = OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE;
                inherited_by_children |=
                    flags & both == both && flags & NO_PROPAGATE_INHERIT_ACE == 0;
            }
        }
        if !direct || (directory && !inherited_by_children) {
            return Err(denied());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standalone_profile_is_private_and_reopens() -> io::Result<()> {
        let base = std::env::temp_dir().join(format!("ZecMail 独立版 {}", rand::random::<u64>()));
        prepare_alpha_root(&base)?;
        prepare(&base.join("config"), &base.join("wallets"))?;
        fs::write(base.join("wallets/example.wallet"), b"fixture")?;
        prepare_alpha_root(&base)?;
        prepare(&base.join("config"), &base.join("wallets"))?;
        assert_eq!(fs::read(base.join("wallets/example.wallet"))?, b"fixture");
        fs::remove_dir_all(base)
    }

    #[test]
    fn private_inheritance_and_link_rejection() -> io::Result<()> {
        let base = std::env::temp_dir().join(format!("ZecMail 权限 {}", rand::random::<u64>()));
        prepare_alpha_root(&base)?;
        let cfg = base.join("配置");
        let wallet = base.join("测试 钱包");
        prepare(&cfg, &wallet)?;
        let original = wallet.join("regtest.wallet.tmp123");
        fs::write(&original, b"fixture")?;
        check(&original, false)?;
        let backup = wallet.join("regtest.wallet.v1.bak");
        fs::rename(&original, &backup)?;
        for suffix in [
            ".lock",
            ".zecmail-id",
            ".zecmail-contacts",
            ".zecmail-outbox",
            ".zecmail-keys-v2",
            ".zecmail-blocklist",
        ] {
            fs::write(wallet.join(format!("regtest.wallet{suffix}")), b"fixture")?;
        }
        fs::write(cfg.join("logs/gui.log.1"), b"fixture")?;
        fs::write(cfg.join("gui-settings.json.tmp"), b"fixture")?;
        prepare(&cfg, &wallet)?;
        let linked = wallet.join("regtest.wallet");
        fs::hard_link(&backup, &linked)?;
        assert!(prepare(&cfg, &wallet).is_err());
        fs::remove_file(linked)?;
        // The file contains only a fixture. A permissive explicit ACE must
        // still be detected even under an otherwise private directory.
        let icacls = PathBuf::from(std::env::var_os("SystemRoot").ok_or_else(denied)?)
            .join("System32/icacls.exe");
        let result = std::process::Command::new(icacls)
            .arg(&backup)
            .args(["/grant", "*S-1-1-0:R"])
            .output()?;
        assert!(result.status.success());
        assert!(prepare(&cfg, &wallet).is_err());
        fs::remove_dir_all(base)
    }
}
