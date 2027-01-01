//! Platform integration for global hotkey hooks (including standalone modifier keys like Right Alt),
//! clipboard backup/restore, selected-text capture (Edit Mode), auto-paste, and active window title.

use arboard::Clipboard;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyEvent {
    /// Start recording (Push-to-Talk key down).
    PressStart,
    /// Stop and commit recording (Push-to-Talk key up).
    PressStop,
    /// Double-tap toggled hands-free mode on.
    HandsFreeStart,
    /// Stop hands-free recording.
    HandsFreeStop,
    /// Cancel active recording (Escape pressed).
    Cancel,
}

#[cfg(windows)]
fn clipboard_sequence_number() -> u32 {
    use windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber;
    unsafe { GetClipboardSequenceNumber() }
}

#[cfg(not(windows))]
fn clipboard_sequence_number() -> u32 {
    0
}

#[cfg(windows)]
fn any_non_ctrl_modifier_held() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_RSHIFT, VK_RMENU, VK_RWIN,
        VK_SHIFT,
    };
    let pressed = |code: u16| unsafe { (GetAsyncKeyState(code as i32) as u16) & 0x8000 != 0 };
    pressed(VK_MENU)
        || pressed(VK_LMENU)
        || pressed(VK_RMENU)
        || pressed(VK_SHIFT)
        || pressed(VK_LSHIFT)
        || pressed(VK_RSHIFT)
        || pressed(VK_LWIN)
        || pressed(VK_RWIN)
}

#[cfg(not(windows))]
fn any_non_ctrl_modifier_held() -> bool {
    false
}

/// Returns true when a `Ctrl+C` result looks like an unselected line copy
/// (e.g. VS Code / Cursor copying the whole current line with a trailing newline)
/// or echoes back the text AquaGemini just pasted.
pub fn is_likely_unselected_copy(raw_copied: &str, last_pasted: Option<&str>) -> bool {
    if raw_copied.ends_with('\n') || raw_copied.ends_with('\r') {
        return true;
    }
    let trimmed = raw_copied.trim();
    if trimmed.is_empty() {
        return true;
    }
    if let Some(prev) = last_pasted.map(|s| s.trim()).filter(|s| !s.is_empty()) {
        if trimmed == prev {
            return true;
        }
        if prev.chars().count() >= 6 && trimmed.contains(prev) {
            return true;
        }
    }
    false
}

/// Captures the currently selected text in the active app by backing up the clipboard,
/// sending Ctrl+C, and checking `GetClipboardSequenceNumber()` to guarantee a NEW copy
/// actually occurred (preventing stale clipboard text from falsely triggering Edit Mode).
/// Returns `(selected_text, original_clipboard_text)`.
pub fn capture_selected_text(
    edit_mode_enabled: bool,
    last_pasted: Option<&str>,
) -> (Option<String>, Option<String>) {
    let original = read_clipboard_text();
    if !edit_mode_enabled {
        return (None, original);
    }

    // Avoid sending Ctrl+C while Alt/Shift/Win are physically held (would turn into Ctrl+Alt+C etc.).
    if any_non_ctrl_modifier_held() {
        return (None, original);
    }

    let seq_before = clipboard_sequence_number();
    send_ctrl_key('C');
    std::thread::sleep(Duration::from_millis(75));
    let seq_after = clipboard_sequence_number();

    // Only treat as Edit Mode if Windows reports that the clipboard actually changed.
    if seq_after == 0 || seq_after == seq_before {
        return (None, original);
    }

    let raw_copied = match read_clipboard_text() {
        Some(s) => s,
        None => return (None, original),
    };

    if is_likely_unselected_copy(&raw_copied, last_pasted) {
        if let Some(ref orig) = original {
            set_clipboard_text(orig);
        }
        return (None, original);
    }

    let trimmed = raw_copied.trim().to_string();
    // Cap selected text length for safety (AquaVoice Edit Mode cap style).
    let selected = if trimmed.is_empty() || trimmed.chars().count() > 12_000 {
        None
    } else {
        Some(trimmed)
    };
    (selected, original)
}

/// Pastes `text` at the current cursor position via clipboard + Ctrl+V,
/// optionally restoring the previous clipboard text afterwards.
pub fn paste_text_into_active_window(
    text: &str,
    original_clipboard: Option<String>,
    restore_clipboard: bool,
) -> Result<(), String> {
    if text.is_empty() {
        if restore_clipboard {
            if let Some(orig) = original_clipboard {
                set_clipboard_text(&orig);
            }
        }
        return Ok(());
    }

    let mut cb = Clipboard::new().map_err(|e| format!("クリップボードアクセス失敗: {e}"))?;
    cb.set_text(text.to_string())
        .map_err(|e| format!("クリップボード書き込み失敗: {e}"))?;

    // Small settle delay so target app sees updated clipboard.
    std::thread::sleep(Duration::from_millis(35));
    send_ctrl_key('V');

    if restore_clipboard {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(260));
            if let Some(orig) = original_clipboard {
                set_clipboard_text(&orig);
            }
        });
    }

    Ok(())
}

pub fn read_clipboard_text() -> Option<String> {
    Clipboard::new().ok()?.get_text().ok()
}

pub fn set_clipboard_text(text: &str) {
    if let Ok(mut cb) = Clipboard::new() {
        let _ = cb.set_text(text.to_string());
    }
}

/// Returns the foreground window title (e.g. "Visual Studio Code", "Slack").
#[cfg(windows)]
pub fn get_active_window_title() -> Option<String> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowTextW};
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return None;
        }
        let mut buf = [0u16; 512];
        let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if len <= 0 {
            return None;
        }
        let title = String::from_utf16_lossy(&buf[..len as usize]);
        let trimmed = title.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    }
}

#[cfg(not(windows))]
pub fn get_active_window_title() -> Option<String> {
    None
}

#[cfg(windows)]
const AQUA_INJECTED_TAG: usize = 0x4151_5541; // "AQUA"

#[cfg(windows)]
fn send_ctrl_key(ch: char) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VK_CONTROL,
    };
    let vk = ch.to_ascii_uppercase() as u16;
    let make_key = |code: u16, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: code,
                wScan: 0,
                dwFlags: if up { KEYEVENTF_KEYUP } else { 0 },
                time: 0,
                dwExtraInfo: AQUA_INJECTED_TAG,
            },
        },
    };
    let inputs = [
        make_key(VK_CONTROL, false),
        make_key(vk, false),
        make_key(vk, true),
        make_key(VK_CONTROL, true),
    ];
    unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        );
    }
}

#[cfg(not(windows))]
fn send_ctrl_key(_ch: char) {
    // No-op on non-Windows hosts.
}

// =========================================================================
// Global Low-Level Keyboard Hook (Windows)
// =========================================================================

#[cfg(windows)]
mod win_hook {
    use super::HotkeyEvent;
    use std::sync::{Arc, Mutex, OnceLock};
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_CAPITAL, VK_CONTROL, VK_DELETE, VK_END, VK_ESCAPE, VK_F1, VK_HOME,
        VK_INSERT, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_NEXT, VK_OEM_1,
        VK_OEM_2, VK_OEM_3, VK_OEM_4, VK_OEM_5, VK_OEM_6, VK_OEM_7, VK_OEM_COMMA, VK_OEM_MINUS,
        VK_OEM_PERIOD, VK_OEM_PLUS, VK_PAUSE, VK_PRIOR, VK_RCONTROL, VK_RMENU, VK_RSHIFT,
        VK_RWIN, VK_SCROLL, VK_SHIFT, VK_SNAPSHOT, VK_SPACE, VK_TAB,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetMessageW, SetWindowsHookExW, TranslateMessage,
        UnhookWindowsHookEx, KBDLLHOOKSTRUCT, MSG, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP,
        WM_SYSKEYDOWN, WM_SYSKEYUP,
    };

    #[derive(Clone, Debug)]
    pub struct ParsedHotkey {
        pub vk: u16,
        pub need_ctrl: bool,
        pub need_alt: bool,
        pub need_shift: bool,
        pub need_win: bool,
    }

    impl ParsedHotkey {
        pub fn parse(spec: &str) -> Self {
            let mut need_ctrl = false;
            let mut need_alt = false;
            let mut need_shift = false;
            let mut need_win = false;
            let mut vk = VK_RMENU;

            let parts: Vec<String> = spec
                .split('+')
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty())
                .collect();

            for (idx, part) in parts.iter().enumerate() {
                let is_last = idx + 1 == parts.len();
                match part.as_str() {
                    "rightalt" | "ralt" | "rmenu" | "altgr" => vk = VK_RMENU,
                    "leftalt" | "lalt" | "lmenu" => vk = VK_LMENU,
                    "rightctrl" | "rctrl" | "rcontrol" => vk = VK_RCONTROL,
                    "leftctrl" | "lctrl" | "lcontrol" => vk = VK_LCONTROL,
                    "rightshift" | "rshift" => vk = VK_RSHIFT,
                    "leftshift" | "lshift" => vk = VK_LSHIFT,
                    "rightwin" | "rwin" => vk = VK_RWIN,
                    "leftwin" | "lwin" => vk = VK_LWIN,
                    "ctrl" | "control" => {
                        if is_last && parts.len() == 1 {
                            vk = VK_RCONTROL;
                        } else {
                            need_ctrl = true;
                        }
                    }
                    "alt" => {
                        if is_last && parts.len() == 1 {
                            vk = VK_RMENU;
                        } else {
                            need_alt = true;
                        }
                    }
                    "shift" => {
                        if is_last && parts.len() == 1 {
                            vk = VK_RSHIFT;
                        } else {
                            need_shift = true;
                        }
                    }
                    "win" | "meta" | "super" => {
                        if is_last && parts.len() == 1 {
                            vk = VK_LWIN;
                        } else {
                            need_win = true;
                        }
                    }
                    "space" => vk = VK_SPACE,
                    "tab" => vk = VK_TAB,
                    "capslock" | "caps" => vk = VK_CAPITAL,
                    "insert" | "ins" => vk = VK_INSERT,
                    "delete" | "del" => vk = VK_DELETE,
                    "home" => vk = VK_HOME,
                    "end" => vk = VK_END,
                    "pageup" | "pgup" => vk = VK_PRIOR,
                    "pagedown" | "pgdn" => vk = VK_NEXT,
                    "pause" | "break" => vk = VK_PAUSE,
                    "scrolllock" => vk = VK_SCROLL,
                    "printscreen" | "prtsc" => vk = VK_SNAPSHOT,
                    "backquote" | "`" | "~" => vk = VK_OEM_3,
                    "semicolon" | ";" => vk = VK_OEM_1,
                    "slash" | "/" => vk = VK_OEM_2,
                    "bracketleft" | "[" => vk = VK_OEM_4,
                    "backslash" | "\\" => vk = VK_OEM_5,
                    "bracketright" | "]" => vk = VK_OEM_6,
                    "quote" | "'" => vk = VK_OEM_7,
                    "comma" | "," => vk = VK_OEM_COMMA,
                    "minus" | "-" => vk = VK_OEM_MINUS,
                    "period" | "." => vk = VK_OEM_PERIOD,
                    "equal" | "=" => vk = VK_OEM_PLUS,
                    s if s.starts_with('f') && s.len() >= 2 && s.len() <= 3 => {
                        if let Ok(n) = s[1..].parse::<u16>() {
                            if (1..=24).contains(&n) {
                                vk = VK_F1 + (n - 1);
                            }
                        }
                    }
                    s if s.len() == 1 => {
                        let b = s.as_bytes()[0];
                        if b.is_ascii_lowercase() {
                            vk = (b.to_ascii_uppercase()) as u16;
                        } else if b.is_ascii_digit() {
                            vk = b as u16;
                        }
                    }
                    _ => {}
                }
            }

            Self {
                vk,
                need_ctrl,
                need_alt,
                need_shift,
                need_win,
            }
        }

        fn is_standalone_modifier(&self) -> bool {
            !self.need_ctrl
                && !self.need_alt
                && !self.need_shift
                && !self.need_win
                && matches!(
                    self.vk,
                    VK_RMENU
                        | VK_LMENU
                        | VK_RCONTROL
                        | VK_LCONTROL
                        | VK_RSHIFT
                        | VK_LSHIFT
                        | VK_LWIN
                        | VK_RWIN
                )
        }

        fn modifiers_match(&self) -> bool {
            let pressed = |code: u16| unsafe { (GetAsyncKeyState(code as i32) as u16) & 0x8000 != 0 };
            let ctrl = pressed(VK_CONTROL) || pressed(VK_LCONTROL) || pressed(VK_RCONTROL);
            let alt = pressed(VK_MENU) || pressed(VK_LMENU) || pressed(VK_RMENU);
            let shift = pressed(VK_SHIFT) || pressed(VK_LSHIFT) || pressed(VK_RSHIFT);
            let win = pressed(VK_LWIN) || pressed(VK_RWIN);

            if self.is_standalone_modifier() {
                // Allow triggering a standalone modifier key when no *other* modifiers are held.
                let other_ctrl = !matches!(self.vk, VK_LCONTROL | VK_RCONTROL) && ctrl;
                let other_alt = !matches!(self.vk, VK_LMENU | VK_RMENU) && alt;
                let other_shift = !matches!(self.vk, VK_LSHIFT | VK_RSHIFT) && shift;
                let other_win = !matches!(self.vk, VK_LWIN | VK_RWIN) && win;
                return !(other_ctrl || other_alt || other_shift || other_win);
            }

            ctrl == self.need_ctrl
                && alt == self.need_alt
                && shift == self.need_shift
                && win == self.need_win
        }
    }

    struct HookState {
        hotkey: ParsedHotkey,
        double_tap_enabled: bool,
        push_to_talk_enabled: bool,
        key_held: bool,
        hands_free_active: bool,
        last_tap_up: Option<Instant>,
        last_tap_down: Option<Instant>,
        event_tx: std::sync::mpsc::Sender<HotkeyEvent>,
    }

    static HOOK_STATE: OnceLock<Mutex<HookState>> = OnceLock::new();

    unsafe extern "system" fn low_level_keyboard_proc(
        n_code: i32,
        w_param: WPARAM,
        l_param: LPARAM,
    ) -> LRESULT {
        if n_code >= 0 {
            let info = &*(l_param as *const KBDLLHOOKSTRUCT);
            // Ignore only AquaGemini's own synthetic keystrokes (Ctrl+C / Ctrl+V),
            // while still allowing software-remapped keys like F15 from Stream Deck,
            // AutoHotkey, PowerToys, Logi Options+, etc.
            if info.dwExtraInfo == super::AQUA_INJECTED_TAG {
                return CallNextHookEx(std::ptr::null_mut(), n_code, w_param, l_param);
            }

            let vk = info.vkCode as u16;
            let is_down = w_param as u32 == WM_KEYDOWN || w_param as u32 == WM_SYSKEYDOWN;
            let is_up = w_param as u32 == WM_KEYUP || w_param as u32 == WM_SYSKEYUP;

            if let Some(mutex) = HOOK_STATE.get() {
                let (event_to_emit, tx, consume) = {
                    let mut st = mutex.lock().unwrap();
                    let mut out = None;
                    let mut consume = false;

                    if is_down && vk == VK_ESCAPE && (st.key_held || st.hands_free_active) {
                        st.key_held = false;
                        st.hands_free_active = false;
                        out = Some(HotkeyEvent::Cancel);
                        consume = true;
                    } else if vk == st.hotkey.vk {
                        if is_down {
                            if st.key_held {
                                // Swallow auto-repeat keydown events so Space/key never leaks while held.
                                consume = true;
                            } else if st.hotkey.modifiers_match() {
                                st.key_held = true;
                                consume = true;
                                let now = Instant::now();
                                if st.hands_free_active {
                                    st.hands_free_active = false;
                                    st.last_tap_up = None;
                                    out = Some(HotkeyEvent::HandsFreeStop);
                                } else if st.double_tap_enabled
                                    && st
                                        .last_tap_up
                                        .map(|t| now.duration_since(t) < Duration::from_millis(320))
                                        .unwrap_or(false)
                                {
                                    st.hands_free_active = true;
                                    st.last_tap_up = None;
                                    out = Some(HotkeyEvent::HandsFreeStart);
                                } else if st.push_to_talk_enabled {
                                    st.last_tap_down = Some(now);
                                    out = Some(HotkeyEvent::PressStart);
                                } else {
                                    // Toggle mode when Push-to-Talk is disabled
                                    st.hands_free_active = true;
                                    out = Some(HotkeyEvent::HandsFreeStart);
                                }
                            }
                        } else if is_up && st.key_held {
                            st.key_held = false;
                            consume = true;
                            let now = Instant::now();
                            let was_short_tap = st
                                .last_tap_down
                                .map(|t| now.duration_since(t) < Duration::from_millis(280))
                                .unwrap_or(false);
                            if !st.hands_free_active && st.push_to_talk_enabled {
                                if was_short_tap && st.double_tap_enabled {
                                    st.last_tap_up = Some(now);
                                }
                                out = Some(HotkeyEvent::PressStop);
                            }
                        }
                    }

                    (out, st.event_tx.clone(), consume)
                };

                if let Some(ev) = event_to_emit {
                    // Non-blocking send preserves strict PressStart -> PressStop ordering
                    // without ever stalling WH_KEYBOARD_LL.
                    let _ = tx.send(ev);
                }

                if consume {
                    return 1;
                }
            }
        }

        CallNextHookEx(std::ptr::null_mut(), n_code, w_param, l_param)
    }

    pub fn install_hook(
        hotkey_spec: String,
        push_to_talk_enabled: bool,
        double_tap_enabled: bool,
        callback: Arc<dyn Fn(HotkeyEvent) + Send + Sync + 'static>,
    ) {
        let (event_tx, event_rx) = std::sync::mpsc::channel::<HotkeyEvent>();

        std::thread::Builder::new()
            .name("aquagemini-hotkey-worker".to_string())
            .spawn(move || {
                while let Ok(ev) = event_rx.recv() {
                    callback(ev);
                }
            })
            .ok();

        let initial = HookState {
            hotkey: ParsedHotkey::parse(&hotkey_spec),
            double_tap_enabled,
            push_to_talk_enabled,
            key_held: false,
            hands_free_active: false,
            last_tap_up: None,
            last_tap_down: None,
            event_tx,
        };
        let _ = HOOK_STATE.set(Mutex::new(initial));

        std::thread::Builder::new()
            .name("aquagemini-win-hotkey-hook".to_string())
            .spawn(|| unsafe {
                let h_instance = GetModuleHandleW(std::ptr::null());
                let hook = SetWindowsHookExW(
                    WH_KEYBOARD_LL,
                    Some(low_level_keyboard_proc),
                    h_instance,
                    0,
                );
                if hook.is_null() {
                    eprintln!("[AquaGemini] Failed to install WH_KEYBOARD_LL hook.");
                    return;
                }
                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                UnhookWindowsHookEx(hook);
            })
            .ok();
    }

    pub fn update_hook_config(
        hotkey_spec: &str,
        push_to_talk_enabled: bool,
        double_tap_enabled: bool,
    ) {
        if let Some(mutex) = HOOK_STATE.get() {
            let mut st = mutex.lock().unwrap();
            st.hotkey = ParsedHotkey::parse(hotkey_spec);
            st.push_to_talk_enabled = push_to_talk_enabled;
            st.double_tap_enabled = double_tap_enabled;
            st.key_held = false;
            st.hands_free_active = false;
        }
    }

    pub fn reset_hook_session_flags() {
        if let Some(mutex) = HOOK_STATE.get() {
            let mut st = mutex.lock().unwrap();
            st.key_held = false;
            st.hands_free_active = false;
        }
    }
}

pub fn install_global_hotkey<F>(
    hotkey_spec: String,
    push_to_talk_enabled: bool,
    double_tap_enabled: bool,
    callback: F,
) where
    F: Fn(HotkeyEvent) + Send + Sync + 'static,
{
    #[cfg(windows)]
    win_hook::install_hook(
        hotkey_spec,
        push_to_talk_enabled,
        double_tap_enabled,
        std::sync::Arc::new(callback),
    );
    #[cfg(not(windows))]
    {
        let _ = (hotkey_spec, push_to_talk_enabled, double_tap_enabled, callback);
    }
}

pub fn update_global_hotkey_config(
    hotkey_spec: &str,
    push_to_talk_enabled: bool,
    double_tap_enabled: bool,
) {
    #[cfg(windows)]
    win_hook::update_hook_config(hotkey_spec, push_to_talk_enabled, double_tap_enabled);
    #[cfg(not(windows))]
    {
        let _ = (hotkey_spec, push_to_talk_enabled, double_tap_enabled);
    }
}

pub fn reset_hotkey_session_flags() {
    #[cfg(windows)]
    win_hook::reset_hook_session_flags();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_line_copies_and_echoed_last_paste() {
        // VS Code / Cursor line copy always ends with a newline
        assert!(is_likely_unselected_copy("現在入力中です。\r\n", None));
        assert!(is_likely_unselected_copy("現在入力中です。\n", None));

        // Echoing previous paste should be ignored
        assert!(is_likely_unselected_copy(
            "現在入力中です。",
            Some("現在入力中です。")
        ));
        assert!(is_likely_unselected_copy(
            "現在入力中です。テスト入力中です。",
            Some("現在入力中です。")
        ));

        // Genuine short explicit selection without newline should be accepted
        assert!(!is_likely_unselected_copy(
            "これを丁寧に書き直したい",
            Some("別の直前テキストです")
        ));
    }
}
