//! `SendInput` injection primitives and virtual-desktop coordinate mapping.
//!
//! Keyboard events use virtual keys (`wVk`) or UTF-16 code units
//! (`KEYEVENTF_UNICODE`); the Pause key (VK 19) is sent through `wVk`, never
//! as a scan code. Mouse movement is normalized to the 0..=65535 absolute
//! coordinate space over the virtual desktop or the primary capture rect.

use crate::error::CaptureError;
use crate::monitor::Rect;
use std::mem::size_of;
use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_HWHEEL,
    MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP,
    MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK,
    MOUSEEVENTF_WHEEL, MOUSEINPUT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_CXSCREEN, SM_CXVIRTUALSCREEN, SM_CYSCREEN, SM_CYVIRTUALSCREEN,
    SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SYSTEM_METRICS_INDEX,
};

const MAX_BATCH_INPUTS: usize = 64;

/// Mouse button injected through [`send_mouse_button`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

fn send_inputs(inputs: &[INPUT]) -> Result<(), CaptureError> {
    if inputs.is_empty() {
        return Ok(());
    }
    let expected = inputs.len() as u32;
    let injected = unsafe { SendInput(expected, inputs.as_ptr(), size_of::<INPUT>() as i32) };
    if injected != expected {
        return Err(CaptureError::SendInput {
            injected,
            expected,
            code: unsafe { GetLastError() },
        });
    }
    Ok(())
}

fn key_input(vk: u16, scan: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn mouse_input(dx: i32, dy: i32, mouse_data: u32, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: mouse_data,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// Inject one virtual-key transition. `extended` maps to
/// `KEYEVENTF_EXTENDEDKEY`; `up` maps to `KEYEVENTF_KEYUP`. Scan codes are
/// never populated (`wScan = 0`), including for Pause (VK 19).
pub fn inject_key(vk: u16, extended: bool, up: bool) -> Result<(), CaptureError> {
    let mut flags = 0u32;
    if extended {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    let input = key_input(vk, 0, flags);
    send_inputs(&[input])
}

/// Inject literal text as UTF-16 code units with `KEYEVENTF_UNICODE`.
/// Each code unit sends a key-down and key-up pair; at most 64 `INPUT`
/// records (32 code units) are submitted per `SendInput` call.
pub fn inject_unicode_text(text: &str) -> Result<(), CaptureError> {
    if text.is_empty() {
        return Ok(());
    }
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut batch: Vec<INPUT> = Vec::with_capacity(MAX_BATCH_INPUTS);
    for chunk in units.chunks(MAX_BATCH_INPUTS / 2) {
        batch.clear();
        for &unit in chunk {
            batch.push(key_input(0, unit, KEYEVENTF_UNICODE));
            batch.push(key_input(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
        }
        send_inputs(&batch)?;
    }
    Ok(())
}

fn metric(index: SYSTEM_METRICS_INDEX) -> i32 {
    unsafe { GetSystemMetrics(index) }
}

/// Primary monitor size in physical pixels (`SM_CXSCREEN`/`SM_CYSCREEN`).
pub fn input_desktop_size() -> Result<(u32, u32), CaptureError> {
    let width = metric(SM_CXSCREEN);
    let height = metric(SM_CYSCREEN);
    if width <= 0 || height <= 0 {
        return Err(CaptureError::Input(format!(
            "invalid primary desktop size {width}x{height}"
        )));
    }
    Ok((width as u32, height as u32))
}

/// Virtual desktop bounds in signed virtual-screen coordinates.
pub fn virtual_screen_rect() -> Result<Rect, CaptureError> {
    let left = metric(SM_XVIRTUALSCREEN);
    let top = metric(SM_YVIRTUALSCREEN);
    let width = metric(SM_CXVIRTUALSCREEN);
    let height = metric(SM_CYVIRTUALSCREEN);
    if width <= 0 || height <= 0 {
        return Err(CaptureError::Input(format!(
            "invalid virtual screen size {width}x{height}"
        )));
    }
    let right = left
        .checked_add(width)
        .ok_or_else(|| CaptureError::Input("virtual screen horizontal overflow".to_string()))?;
    let bottom = top
        .checked_add(height)
        .ok_or_else(|| CaptureError::Input("virtual screen vertical overflow".to_string()))?;
    Ok(Rect {
        left,
        top,
        right,
        bottom,
    })
}

/// Map a normalized absolute coordinate (`0..=65535`) back to a pixel inside
/// `origin..origin+extent`. Pure helper for normalized protocol coordinates.
pub fn normalize_to_pixel(coord: u16, origin: i32, extent: i32) -> i32 {
    if extent <= 1 {
        return origin;
    }
    let span = extent as i64 - 1;
    let offset = (coord as i64 * span + 32767) / 65535;
    origin + offset as i32
}

/// Map a pixel coordinate to the normalized absolute coordinate space,
/// clamping to `origin..origin+extent`.
pub(crate) fn pixel_to_normalized(pixel: i32, origin: i32, extent: i32) -> u16 {
    if extent <= 1 {
        return 0;
    }
    let span = extent as i64 - 1;
    let relative = (pixel as i64 - origin as i64).clamp(0, span);
    let scaled = (relative * 65535 + span / 2) / span;
    scaled.clamp(0, 65535) as u16
}

/// Move the pointer to pixel `(px, py)` inside the rect
/// `left..left+width`, `top..top+height` using virtual-desktop absolute
/// coordinates (`MOUSEEVENTF_MOVE | ABSOLUTE | VIRTUALDESK`).
pub fn send_mouse_move_absolute(
    px: i32,
    py: i32,
    left: i32,
    top: i32,
    width: i32,
    height: i32,
) -> Result<(), CaptureError> {
    if width <= 0 || height <= 0 {
        return Err(CaptureError::Input(format!(
            "invalid mouse mapping rect {width}x{height}"
        )));
    }
    let norm_x = pixel_to_normalized(px, left, width) as i32;
    let norm_y = pixel_to_normalized(py, top, height) as i32;
    let flags = MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK;
    send_inputs(&[mouse_input(norm_x, norm_y, 0, flags)])
}

fn button_flags(button: MouseButton, pressed: bool) -> u32 {
    match (button, pressed) {
        (MouseButton::Left, true) => MOUSEEVENTF_LEFTDOWN,
        (MouseButton::Left, false) => MOUSEEVENTF_LEFTUP,
        (MouseButton::Right, true) => MOUSEEVENTF_RIGHTDOWN,
        (MouseButton::Right, false) => MOUSEEVENTF_RIGHTUP,
        (MouseButton::Middle, true) => MOUSEEVENTF_MIDDLEDOWN,
        (MouseButton::Middle, false) => MOUSEEVENTF_MIDDLEUP,
    }
}

/// Press or release a mouse button at the current pointer position.
pub fn send_mouse_button(button: MouseButton, pressed: bool) -> Result<(), CaptureError> {
    let input = mouse_input(0, 0, 0, button_flags(button, pressed));
    send_inputs(&[input])
}

/// Inject raw wheel deltas: `dy` scrolls vertically (positive = up/away) and
/// `dx` horizontally (positive = right). `(0, 0)` is a no-op.
pub fn send_wheel(dx: i32, dy: i32) -> Result<(), CaptureError> {
    if dx == 0 && dy == 0 {
        return Ok(());
    }
    let mut inputs = Vec::with_capacity(2);
    if dy != 0 {
        inputs.push(mouse_input(0, 0, dy as u32, MOUSEEVENTF_WHEEL));
    }
    if dx != 0 {
        inputs.push(mouse_input(0, 0, dx as u32, MOUSEEVENTF_HWHEEL));
    }
    send_inputs(&inputs)
}

#[cfg(test)]
#[path = "input_tests.rs"]
mod tests;
