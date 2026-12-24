//! Windows-only modal password entry. Never read stdin, arguments or the clipboard.
//! Only public labels go in the template. No password is inserted into a diagnostic.
use std::cell::Cell;
use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::HWND,
    UI::{
        Controls::{EM_EMPTYUNDOBUFFER, EM_SETLIMITTEXT},
        WindowsAndMessaging::*,
    },
};
use zeroize::Zeroizing;

pub type Passwords = Vec<Zeroizing<String>>;
const TITLE: &str = "ZecMail 官方金库 · 离线导出 R2";
const UI_ERROR: &str = "无法打开或读取 Windows 密码框，未导出。请在本机桌面重新打开 R2。";
const HINT: i32 = 10;
const RULES: &str = "每份使用不同密码，至少 16 个字符，最多 256 个 UTF-8 字节。首尾不要留空格。";
const SLOTS: [usize; 3] = [1, 2, 3];

pub fn valid(s: &str) -> bool {
    s.len() <= 256
        && s.chars().count() >= 16
        && s.trim() == s
        && !s.chars().any(|c| c.is_control() || c == '\u{feff}')
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub fn notice(text: &str, error: bool) {
    let style = if error {
        MB_ICONERROR
    } else {
        MB_ICONINFORMATION
    };
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(text).as_ptr(),
            wide(TITLE).as_ptr(),
            MB_OK | style | MB_SETFOREGROUND,
        );
    }
}

fn first(i: usize) -> i32 {
    100 + 2 * i as i32
}

// Build a standard DLGTEMPLATE in dialog units. Win32 requires an aligned DWORD
// for the header and every DLGITEMTEMPLATE, plus UTF-16 NUL-terminated strings.
fn template(address: &str, ids: &[usize]) -> Vec<u32> {
    let style = WS_POPUP
        | WS_CAPTION
        | WS_SYSMENU
        | (DS_SETFONT | DS_CENTER | DS_MODALFRAME | DS_SETFOREGROUND) as u32;
    let y = 90 + ids.len() as u16 * 25;
    let mut words = vec![
        style as u16,
        (style >> 16) as u16,
        0,
        0,
        0,
        0,
        0,
        384,
        y + 52,
        0,
        0,
    ];
    words.extend(wide(TITLE));
    words.push(9);
    words.extend(wide("Microsoft YaHei UI"));
    let mut item = |class: u16, id: i32, style: u32, [x, top, w, h]: [u16; 4], text: &str| {
        words[4] += 1;
        if words.len() % 2 != 0 {
            words.push(0)
        }
        let style = style | WS_CHILD | WS_VISIBLE;
        words.extend([
            style as u16,
            (style >> 16) as u16,
            0,
            0,
            x,
            top,
            w,
            h,
            id as u16,
            0xffff,
            class,
        ]);
        words.extend(wide(text));
        words.push(0);
    };
    const LABEL: u16 = 0x82;
    const INPUT: u16 = 0x81;
    const BUTTON: u16 = 0x80;
    let note = if ids.len() == 3 {
        "本机可用份额 3/3     请核对完整收款地址，再设置离线备份密码。"
    } else {
        "注意：本机仅有 2/3 份额可用。请立即分开备份余下两份。"
    };
    item(LABEL, -1, 0, [12, 10, 360, 13], note);
    // The canonical address is ASCII. Break it explicitly to avoid clipping.
    let lines = address
        .as_bytes()
        .chunks(54)
        .map(String::from_utf8_lossy)
        .collect::<Vec<_>>()
        .join("\r\n");
    item(LABEL, -1, 0, [12, 26, 360, 29], &lines);
    item(LABEL, -1, 0, [12, 56, 360, 15], RULES);
    item(LABEL, -1, 0, [62, 75, 149, 13], "新备份密码");
    item(LABEL, -1, 0, [222, 75, 150, 13], "再次输入");
    for (row, &i) in ids.iter().enumerate() {
        let top = 90 + 25 * row as u16;
        item(LABEL, -1, 0, [12, top + 3, 48, 14], &format!("第 {i} 份"));
        for (id, x) in [(first(i), 62), (first(i) + 1, 222)] {
            item(
                INPUT,
                id,
                WS_TABSTOP | WS_BORDER | (ES_PASSWORD | ES_AUTOHSCROLL) as u32,
                [x, top, 150, 17],
                "",
            );
        }
    }
    item(
        LABEL,
        HINT,
        0,
        [12, y, 360, 16],
        "密码不会写入备份文件。取消将放弃本次输入。",
    );
    item(
        BUTTON,
        IDOK,
        WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
        [202, y + 20, 98, 21],
        "导出并验证",
    );
    item(BUTTON, IDCANCEL, WS_TABSTOP, [308, y + 20, 64, 21], "取消");
    words.push(0);
    words
        .chunks_exact(2)
        .map(|v| u32::from(v[0]) | (u32::from(v[1]) << 16))
        .collect()
}

// Reserve a sentinel code unit past the byte limit, so an overlong value
// always fails validation instead of being silently accepted as its prefix.
unsafe fn read_field(hwnd: HWND, id: i32) -> Result<Zeroizing<String>, &'static str> {
    let input = GetDlgItem(hwnd, id);
    if input.is_null() {
        return Err(UI_ERROR);
    }
    let len = GetWindowTextLengthW(input);
    if !(0..=256).contains(&len) {
        return Err("密码过长，请缩短后再试。");
    }
    let mut buf = Zeroizing::new([0u16; 258]);
    let n = GetDlgItemTextW(hwnd, id, buf.as_mut_ptr(), buf.len() as i32);
    if n as i32 != len {
        return Err(UI_ERROR);
    }
    let mut text = Zeroizing::new(String::with_capacity(3 * n as usize));
    for c in char::decode_utf16(buf[..n as usize].iter().copied()) {
        text.push(c.map_err(|_| "输入中有无效字符，请重新输入。")?);
    }
    Ok(text)
}

unsafe fn collect(hwnd: HWND, mask: isize) -> Result<Passwords, (i32, String)> {
    let mut passwords = Vec::new();
    for i in SLOTS.into_iter().filter(|n| mask & (1 << n) != 0) {
        let id = first(i);
        let pw = read_field(hwnd, id).map_err(|e| (id, format!("第 {i} 份：{e}")))?;
        if !valid(&pw) {
            let problem = if pw.chars().count() < 16 {
                "请至少输入 16 个字符。"
            } else if pw.len() > 256 {
                "请缩短到 256 个 UTF-8 字节以内。"
            } else {
                "请移除首尾空格、控制字符和字节顺序标记。"
            };
            return Err((id, format!("第 {i} 份：{problem}")));
        }
        let again = read_field(hwnd, id + 1).map_err(|e| (id + 1, format!("第 {i} 份：{e}")))?;
        if pw != again {
            return Err((id + 1, format!("第 {i} 份：两次输入不一致，请重新确认。")));
        }
        if passwords.contains(&pw) {
            return Err((id, format!("第 {i} 份：密码与其他份额重复，请换一个密码。")));
        }
        passwords.push(pw);
    }
    Ok(passwords)
}

// This thread runs exactly one synchronous modal dialog. Only a non-secret
// slot bitmask is passed to Windows. Take and clear the result on every exit.
thread_local! { static ACCEPTED: Cell<Option<Passwords>> = const { Cell::new(None) }; }

unsafe extern "system" fn dialog(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
    if msg == WM_INITDIALOG {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, l);
        for i in SLOTS {
            if l & (1 << i) != 0 {
                for id in [first(i), first(i) + 1] {
                    SendDlgItemMessageW(hwnd, id, EM_SETLIMITTEXT, 257, 0);
                }
            }
        }
        return 1;
    }
    let action = match msg {
        WM_COMMAND if (w >> 16) == 0 => (w & 0xffff) as i32,
        WM_CLOSE => IDCANCEL,
        _ => return 0,
    };
    if action != IDOK && action != IDCANCEL {
        return 0;
    }
    let mask = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
    if action == IDOK {
        match collect(hwnd, mask) {
            Ok(values) => ACCEPTED.set(Some(values)),
            Err((id, reason)) => {
                SetDlgItemTextW(hwnd, HINT, wide(&reason).as_ptr());
                SendMessageW(hwnd, WM_NEXTDLGCTL, GetDlgItem(hwnd, id) as usize, 1);
                return 1;
            }
        }
    }
    for i in SLOTS {
        if mask & (1 << i) != 0 {
            for id in [first(i), first(i) + 1] {
                SetDlgItemTextW(hwnd, id, [0u16].as_ptr());
                SendDlgItemMessageW(hwnd, id, EM_EMPTYUNDOBUFFER, 0, 0);
            }
        }
    }
    EndDialog(hwnd, action as isize);
    1
}

fn show(address: &str, ids: &[usize], handler: DLGPROC) -> Result<Option<Passwords>, String> {
    if !(2..=3).contains(&ids.len())
        || ids.iter().any(|i| !SLOTS.contains(i))
        || !ids.windows(2).all(|w| w[0] < w[1])
    {
        return Err(UI_ERROR.into());
    }
    let form = template(address, ids);
    let mask = ids.iter().fold(0isize, |m, i| m | (1 << i));
    ACCEPTED.set(None);
    // SAFETY: the aligned template outlives the synchronous modal message loop.
    let result = unsafe {
        DialogBoxIndirectParamW(null_mut(), form.as_ptr().cast(), null_mut(), handler, mask)
    };
    match (result, ACCEPTED.take()) {
        (r, Some(p)) if r == IDOK as isize && p.len() == ids.len() => Ok(Some(p)),
        (r, _) if r == IDCANCEL as isize => Ok(None),
        _ => Err(UI_ERROR.into()),
    }
}

pub fn ask(address: &str, ids: &[usize]) -> Result<Option<Passwords>, String> {
    show(address, ids, Some(dialog))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use windows_sys::Win32::UI::Controls::{EM_GETLIMITTEXT, EM_GETPASSWORDCHAR};

    pub fn example(i: usize) -> String {
        match i {
            1 => "测试".repeat(8),
            2 => "🧪".repeat(64),
            _ => "test-only password #3".into(),
        }
    }
    #[test]
    fn unicode_limits_and_whitespace() {
        assert!(!valid(&"中".repeat(15)));
        assert!(valid(&"中".repeat(16)));
        assert!(valid(&"x".repeat(256)));
        assert!(valid(&example(2)));
        for bad in [
            format!("{}x", example(2)),
            format!("{} ", example(1)),
            format!("\u{feff}{}", example(1)),
            format!("\t{}", example(3)),
            format!("{}\n!", example(3)),
            format!(" {}", example(1)),
        ] {
            assert!(!valid(&bad));
        }
    }

    // Only drive controls created by this test, before the test dialog becomes
    // visible. No external handles, simulated keystrokes or system clipboard.
    unsafe fn fill(hwnd: HWND, id: i32, s: &str) {
        SetDlgItemTextW(hwnd, id, wide(s).as_ptr());
    }
    unsafe fn retry(hwnd: HWND, expected: &str) -> bool {
        SendMessageW(hwnd, WM_COMMAND, IDOK as usize, 0);
        read_field(hwnd, HINT).is_ok_and(|s| s.contains(expected))
    }
    unsafe fn exercise(hwnd: HWND, mask: isize) -> bool {
        for i in SLOTS {
            for id in [first(i), first(i) + 1] {
                if mask & (1 << i) == 0 {
                    if !GetDlgItem(hwnd, id).is_null() {
                        return false;
                    }
                    continue;
                }
                if SendDlgItemMessageW(hwnd, id, EM_GETPASSWORDCHAR, 0, 0) == 0
                    || SendDlgItemMessageW(hwnd, id, EM_GETLIMITTEXT, 0, 0) != 257
                {
                    return false;
                }
                fill(hwnd, id, &example(i));
            }
        }
        if mask == 14 {
            let a = first(1);
            fill(hwnd, a, "tiny");
            if !retry(hwnd, "16") {
                return false;
            }
            fill(hwnd, a, &"x".repeat(257));
            if !retry(hwnd, "过长") {
                return false;
            }
            fill(hwnd, a, &example(3));
            if !retry(hwnd, "不一致") {
                return false;
            }
            fill(hwnd, a, &example(1));
            let b = first(2);
            for id in [b, b + 1] {
                fill(hwnd, id, &example(1));
            }
            if !retry(hwnd, "重复") {
                return false;
            }
            for id in [b, b + 1] {
                fill(hwnd, id, &example(2));
            }
        }
        SendMessageW(hwnd, WM_COMMAND, IDOK as usize, 0);
        ACCEPTED.with(|cell| {
            let data = cell.take();
            let ok = data.is_some();
            cell.set(data);
            ok
        })
    }
    unsafe extern "system" fn scripted(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
        let result = dialog(hwnd, msg, w, l);
        if msg == WM_INITDIALOG && !exercise(hwnd, l) {
            EndDialog(hwnd, -1);
        }
        result
    }
    unsafe extern "system" fn close(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
        let result = dialog(hwnd, msg, w, l);
        if msg == WM_INITDIALOG {
            fill(hwnd, first(1), &example(1));
            SendMessageW(hwnd, WM_CLOSE, 0, 0);
        }
        result
    }
    pub fn submit(address: &str, ids: &[usize]) -> Result<Option<Passwords>, String> {
        show(address, ids, Some(scripted))
    }
    pub fn cancel(address: &str, ids: &[usize]) -> Result<Option<Passwords>, String> {
        show(address, ids, Some(close))
    }
    #[test]
    fn native_masked_fields_retry_cancel_and_sparse_slots() {
        let address = "x".repeat(107);
        for ids in [&[1, 2, 3][..], &[2, 3], &[1, 3], &[1, 2]] {
            let data = submit(&address, ids).unwrap().unwrap();
            assert!(data
                .iter()
                .zip(ids)
                .all(|(pw, &i)| pw.as_str() == example(i)));
            assert!(cancel(&address, ids).unwrap().is_none());
        }
        assert!(submit(&address, &[1]).is_err());
        assert!(submit(&address, &[1, 1]).is_err());
    }
}
