use std::thread;
use std::time::Duration;

use omoide_core::KeySender;
use windows::Win32::UI::Input::KeyboardAndMouse::{keybd_event, KEYEVENTF_KEYUP, VK_CONTROL, VK_V};

pub struct WindowsKeySender;

impl KeySender for WindowsKeySender {
    fn send_paste(&self) -> Result<(), String> {
        // A short pause after focus restoration gives the target window time to
        // become the foreground window before Ctrl+V is injected.
        thread::sleep(Duration::from_millis(60));
        unsafe {
            let control = VK_CONTROL.0 as u8;
            let v = VK_V.0 as u8;
            keybd_event(control, 0, Default::default(), 0);
            keybd_event(v, 0, Default::default(), 0);
            keybd_event(v, 0, KEYEVENTF_KEYUP, 0);
            keybd_event(control, 0, KEYEVENTF_KEYUP, 0);
        }
        Ok(())
    }
}
