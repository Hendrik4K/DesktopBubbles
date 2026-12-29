//! Mausklicks neben einem offenen Ordner, der nicht das aktive Fenster geworden ist.
//! Windows meldet das Verlassen nur dem aktiven Fenster. Lehnt es dem Ordner den Vordergrund ab, bleibt diese Meldung
//! aus. Dann, und nur dann, lässt sich der Ordner die Mausknöpfe melden (Raw Input): kein Hook, kein Wecker, und mit dem
//! Schließen oder Aktivwerden ist es vorbei.
use std::cell::Cell;
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::UI::Input::*;
use windows::Win32::UI::WindowsAndMessaging::{RI_MOUSE_BUTTON_4_DOWN, RI_MOUSE_BUTTON_5_DOWN, RI_MOUSE_LEFT_BUTTON_DOWN, RI_MOUSE_MIDDLE_BUTTON_DOWN, RI_MOUSE_RIGHT_BUTTON_DOWN};

thread_local! {
    static EAR: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
}
fn register(flags: RAWINPUTDEVICE_FLAGS, target: HWND) -> bool {
    let mouse = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: flags, hwndTarget: target };
    unsafe { RegisterRawInputDevices(&[mouse], size_of::<RAWINPUTDEVICE>() as u32) }.is_ok()
}
/// Ab jetzt kommt jede Mausmeldung als WM_INPUT an dieses Fenster.
pub fn listen(h: HWND) {
    if EAR.with(Cell::get) != h && register(RIDEV_INPUTSINK, h) {
        EAR.with(|e| e.set(h));
    }
}
/// Ein Fenster beendet nur sein eigenes Zuhören, nie das eines anderen.
pub fn stop(h: HWND) {
    if !h.is_invalid() && EAR.with(Cell::get) == h {
        register(RIDEV_REMOVE, HWND::default());
        EAR.with(|e| e.set(HWND::default()));
    }
}
pub fn listening(h: HWND) -> bool {
    !h.is_invalid() && EAR.with(Cell::get) == h
}
/// Meldet diese WM_INPUT-Nachricht einen gedrückten Knopf?
pub fn pressed(lp: LPARAM) -> bool {
    let (mut data, mut size) = (RAWINPUT::default(), size_of::<RAWINPUT>() as u32);
    let read = unsafe { GetRawInputData(HRAWINPUT(lp.0 as _), RID_INPUT, Some((&raw mut data).cast()), &mut size, size_of::<RAWINPUTHEADER>() as u32) };
    if read == 0 || read == u32::MAX || data.header.dwType != RIM_TYPEMOUSE.0 {
        return false;
    }
    let buttons = unsafe { data.data.mouse.Anonymous.Anonymous.usButtonFlags } as u32;
    buttons & (RI_MOUSE_LEFT_BUTTON_DOWN | RI_MOUSE_RIGHT_BUTTON_DOWN | RI_MOUSE_MIDDLE_BUTTON_DOWN | RI_MOUSE_BUTTON_4_DOWN | RI_MOUSE_BUTTON_5_DOWN) != 0
}
