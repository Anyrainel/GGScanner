use enigo::{Enigo, Key, KeyboardControllable, MouseButton, MouseControllable};

pub struct WindowsSystemControl {
    enigo: Enigo,
}

impl WindowsSystemControl {
    pub fn new() -> WindowsSystemControl {
        WindowsSystemControl {
            enigo: Enigo::new(),
        }
    }

    pub fn mouse_move_to(&mut self, x: i32, y: i32) -> anyhow::Result<()> {
        self.enigo.mouse_move_to(x, y);

        anyhow::Ok(())
    }

    /// Click at absolute screen coordinates: move, settle, then click. The
    /// settle mirrors the delay game_controller used to apply between
    /// SetCursorPos and SendInput under WGC capture load.
    pub fn mouse_click_at(&mut self, x: i32, y: i32) -> anyhow::Result<()> {
        self.mouse_move_to(x, y)?;
        std::thread::sleep(std::time::Duration::from_millis(10));
        self.mouse_click()
    }

    pub fn mouse_click(&mut self) -> anyhow::Result<()> {
        // Use explicit down/up with a hold delay — enigo's mouse_click sends
        // down+up back-to-back with zero delay. Some game UI elements (especially
        // under high CPU/GPU load or WGC capture) need a minimum hold time to
        // register the click. This matches enigo's key_click which uses 20ms.
        self.enigo.mouse_down(MouseButton::Left);
        std::thread::sleep(std::time::Duration::from_millis(20));
        self.enigo.mouse_up(MouseButton::Left);

        anyhow::Ok(())
    }

    pub fn mouse_drag(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) -> anyhow::Result<()> {
        crate::system_control::gesture::drag(
            self,
            crate::system_control::gesture::DragTiming {
                steps: 30,
                move_settle_ms: 40,
                press_settle_ms: 40,
            },
            x0,
            y0,
            x1,
            y1,
        )
    }

    pub fn mouse_scroll(&mut self, amount: i32, _try_find: bool) -> anyhow::Result<()> {
        self.enigo.mouse_scroll_y(amount);

        anyhow::Ok(())
    }

    /// Send a raw `WM_MOUSEWHEEL` delta. 120 is one detent; smaller values
    /// are a high-resolution wheel tick that some apps ignore.
    pub fn mouse_scroll_wheel_delta(&mut self, delta: i32) -> anyhow::Result<()> {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
            SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_WHEEL, MOUSEINPUT,
        };
        let mut input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: 0,
                    dy: 0,
                    mouseData: delta as u32,
                    dwFlags: MOUSEEVENTF_WHEEL,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        let sent = unsafe { SendInput(1, &input, std::mem::size_of::<INPUT>() as i32) };
        if sent != 1 {
            anyhow::bail!("SendInput MOUSEEVENTF_WHEEL failed");
        }
        anyhow::Ok(())
    }

    pub fn key_press(&mut self, key: Key) -> anyhow::Result<()> {
        if let Key::Layout(c) = key {
            let hkl = target_keyboard_layout();
            if let Some(scan) = resolve_layout_scancode(c, hkl) {
                return send_scancode_click(scan);
            }
        }
        self.enigo.key_click(key);
        anyhow::Ok(())
    }
}

fn ascii_hotkey_vk(c: char) -> Option<u16> {
    match c {
        'a'..='z' => Some(c.to_ascii_uppercase() as u16),
        'A'..='Z' | '0'..='9' => Some(c as u16),
        _ => None,
    }
}

fn target_keyboard_layout() -> windows_sys::Win32::UI::Input::KeyboardAndMouse::HKL {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId,
    };

    unsafe {
        let hwnd = GetForegroundWindow();
        if !hwnd.is_null() {
            let tid = GetWindowThreadProcessId(hwnd, std::ptr::null_mut());
            if tid != 0 {
                let hkl = GetKeyboardLayout(tid);
                if !hkl.is_null() {
                    return hkl;
                }
            }
        }
        GetKeyboardLayout(0)
    }
}

fn resolve_layout_scancode(
    c: char,
    hkl: windows_sys::Win32::UI::Input::KeyboardAndMouse::HKL,
) -> Option<u16> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        MapVirtualKeyExW, MapVirtualKeyW, VkKeyScanExW, MAPVK_VK_TO_VSC,
    };

    let mut buf = [0u16; 2];
    let utf16 = c.encode_utf16(&mut buf);
    if utf16.len() != 1 {
        return None;
    }
    let vk_and_shift = unsafe { VkKeyScanExW(utf16[0], hkl) };
    let vk = if vk_and_shift != -1 {
        // Low byte is the virtual-key code; mask off the high shift-state byte
        // so shifted characters do not break MapVirtualKeyExW.
        (vk_and_shift as u16) & 0x00FF
    } else {
        // Non-Latin layouts (Russian, Ukrainian, Greek, etc.) do not map ASCII
        // letters via VkKeyScanExW and return -1. Fall back to the standard
        // Windows VK_A..=VK_Z / VK_0..=VK_9 code so hotkeys like 'b' and 'c'
        // still resolve to their physical hardware scancode.
        ascii_hotkey_vk(c)?
    };

    let scan = unsafe { MapVirtualKeyExW(u32::from(vk), MAPVK_VK_TO_VSC, hkl) } as u16;
    if scan != 0 {
        return Some(scan);
    }
    let fallback = unsafe { MapVirtualKeyW(u32::from(vk), MAPVK_VK_TO_VSC) } as u16;
    (fallback != 0).then_some(fallback)
}

fn send_scancode_click(scan: u16) -> anyhow::Result<()> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE,
    };

    let send = |flags| {
        let input = INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: 0,
                    wScan: scan,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        let sent = unsafe { SendInput(1, &input, std::mem::size_of::<INPUT>() as i32) };
        if sent != 1 {
            anyhow::bail!("SendInput KEYEVENTF_SCANCODE (scan=0x{scan:02X}) failed");
        }
        Ok(())
    };

    send(KEYEVENTF_SCANCODE)?;
    std::thread::sleep(std::time::Duration::from_millis(20));
    send(KEYEVENTF_SCANCODE | KEYEVENTF_KEYUP)?;
    Ok(())
}

impl crate::system_control::gesture::DragDriver for WindowsSystemControl {
    fn move_to(&mut self, x: i32, y: i32) -> anyhow::Result<()> {
        self.mouse_move_to(x, y)
    }
    fn left_button(&mut self, pressed: bool) -> anyhow::Result<()> {
        if pressed {
            self.enigo.mouse_down(MouseButton::Left);
        } else {
            self.enigo.mouse_up(MouseButton::Left);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_scancode_resolves_ascii_hotkeys_under_russian_and_english_layouts() {
        let en_us = 0x0409_0409usize as windows_sys::Win32::UI::Input::KeyboardAndMouse::HKL;
        let ru_ru = 0x0419_0419usize as windows_sys::Win32::UI::Input::KeyboardAndMouse::HKL;

        for hkl in [en_us, ru_ru] {
            assert_eq!(resolve_layout_scancode('b', hkl), Some(0x30));
            assert_eq!(resolve_layout_scancode('B', hkl), Some(0x30));
            assert_eq!(resolve_layout_scancode('c', hkl), Some(0x2E));
            assert_eq!(resolve_layout_scancode('C', hkl), Some(0x2E));
            assert_eq!(resolve_layout_scancode('f', hkl), Some(0x21));
        }
    }
}
