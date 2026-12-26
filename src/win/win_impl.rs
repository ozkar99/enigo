use std::mem::size_of;

use log::{debug, error, info, warn};
use windows::Win32::Foundation::{LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
};
use windows::Win32::UI::{
    Input::KeyboardAndMouse::{
        GetKeyboardLayout, HKL, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS,
        KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, KEYEVENTF_UNICODE,
        MAP_VIRTUAL_KEY_TYPE, MAPVK_VK_TO_VSC_EX, MAPVK_VSC_TO_VK_EX, MOUSE_EVENT_FLAGS,
        MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
        MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN,
        MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK, MOUSEEVENTF_WHEEL, MOUSEEVENTF_XDOWN,
        MOUSEEVENTF_XUP, MOUSEINPUT, MapVirtualKeyExW, SendInput, VIRTUAL_KEY,
    },
    WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId},
};

use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE, GetDpiForMonitor,
    MDT_EFFECTIVE_DPI, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetSystemMetrics, MONITORINFOF_PRIMARY, SM_CXSCREEN, SM_CXVIRTUALSCREEN,
    SM_CYSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, USER_DEFAULT_SCREEN_DPI,
    WHEEL_DELTA,
};
use windows::core::BOOL;

use crate::{
    Axis, Button, Coordinate, Direction, InputError, InputResult, Key, Keyboard, Monitor, Mouse,
    NewConError, Rect, Settings,
};

type ScanCode = u16;

/// Temporarily switches the calling thread to per-monitor DPI awareness so that
/// screen metrics and cursor coordinates are not virtualized by Windows.
///
/// The previous DPI awareness context is restored when the guard is dropped, so
/// the rest of the application keeps its own DPI mode.
struct ThreadDpiAwarenessGuard {
    previous: Option<DPI_AWARENESS_CONTEXT>,
}

impl ThreadDpiAwarenessGuard {
    fn per_monitor() -> Self {
        // NULL means the context was invalid and the thread was not updated.
        // See https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setthreaddpiawarenesscontext
        let previous =
            unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE) };
        Self {
            previous: (!previous.0.is_null()).then_some(previous),
        }
    }
}

impl Drop for ThreadDpiAwarenessGuard {
    fn drop(&mut self) {
        if let Some(previous) = self.previous.take() {
            unsafe {
                SetThreadDpiAwarenessContext(previous);
            }
        }
    }
}

/// The main struct for handling the event emitting
pub struct Enigo {
    held: (Vec<Key>, Vec<ScanCode>), // Currently held keys
    release_keys_when_dropped: bool,
    dw_extra_info: usize,
    windows_subject_to_mouse_speed_and_acceleration_level: bool,
    _phantom: std::marker::PhantomData<()>, /* Needed to fix compiler complaining about
                                             * unused lifetime
                                             * parameter */
}

fn normalize_axis(coord: i32, origin: i32, extent: i32) -> i32 {
    if extent <= 1 {
        return 0;
    }
    let offset = i64::from(coord) - i64::from(origin);
    let max_offset = i64::from(extent) - 1;
    let clamped = offset.clamp(0, max_offset);
    // Map each physical pixel to the center of its bucket in `0..=65535`.
    // This round-trips cleanly across the entire virtual desktop regardless of
    // monitor count or negative origins.
    let normalized = (clamped * 65_536 + 32_768) / i64::from(extent);
    normalized.clamp(0, 65_535) as i32
}

fn normalize_virtual_desktop_coords(x: i32, y: i32, bounds: Rect) -> InputResult<(i32, i32)> {
    if bounds.width <= 0 || bounds.height <= 0 {
        return Err(InputError::Simulate(
            "could not get the dimensions of the virtual desktop",
        ));
    }
    Ok((
        normalize_axis(x, bounds.x, bounds.width),
        normalize_axis(y, bounds.y, bounds.height),
    ))
}

unsafe extern "system" fn monitor_enum_proc(
    hmonitor: HMONITOR,
    _hdc: HDC,
    _rect: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    let monitors = unsafe { &mut *(lparam.0 as *mut Vec<Monitor>) };
    let mut info = MONITORINFOEXW {
        monitorInfo: MONITORINFO {
            cbSize: size_of::<MONITORINFOEXW>() as u32,
            ..Default::default()
        },
        ..Default::default()
    };
    if unsafe { GetMonitorInfoW(hmonitor, (&raw mut info).cast::<MONITORINFO>()) }.as_bool() {
        let r = info.monitorInfo.rcMonitor;
        let is_primary = (info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY) != 0;
        let name_len = info
            .szDevice
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(info.szDevice.len());
        let name = String::from_utf16_lossy(&info.szDevice[..name_len]);
        let name = (!name.is_empty()).then_some(name);

        let mut dpi_x = 0u32;
        let mut dpi_y = 0u32;
        let scale_factor = if unsafe {
            GetDpiForMonitor(hmonitor, MDT_EFFECTIVE_DPI, &raw mut dpi_x, &raw mut dpi_y)
        }
        .is_ok()
            && dpi_x > 0
        {
            f64::from(dpi_x) / f64::from(USER_DEFAULT_SCREEN_DPI)
        } else {
            1.0
        };

        monitors.push(Monitor {
            id: hmonitor.0 as usize as u64,
            name,
            x: r.left,
            y: r.top,
            width: r.right - r.left,
            height: r.bottom - r.top,
            is_primary,
            scale_factor,
        });
    }
    BOOL(1)
}

fn send_input(input: &[INPUT]) -> InputResult<()> {
    if input.is_empty() {
        return Ok(());
    }
    let Ok(input_size): Result<i32, _> = size_of::<INPUT>().try_into() else {
        return Err(InputError::InvalidInput(
            "the size of the INPUT was so large, the size exceeded i32::MAX",
        ));
    };
    let Ok(input_len) = u32::try_from(input.len()) else {
        return Err(InputError::InvalidInput(
            "the number of INPUT was so large, the length of the Vec exceeded u32::MAX",
        ));
    };
    if unsafe { SendInput(input, input_size) } == input_len {
        Ok(())
    } else {
        let last_err = std::io::Error::last_os_error();
        error!("{last_err}");
        Err(InputError::Simulate(
            "not all input events were sent. they may have been blocked by UIPI",
        ))
    }
}

fn mouse_event(
    flags: MOUSE_EVENT_FLAGS,
    data: i32,
    dx: i32,
    dy: i32,
    dw_extra_info: usize,
) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: data as u32, /* mouseData unfortunately is defined as unsigned even
                                         * though we need negative values as well */
                dwFlags: flags,
                time: 0, /* Always set it to 0 (see https://web.archive.org/web/20231004113147/https://devblogs.microsoft.com/oldnewthing/20121101-00/?p=6193) */
                dwExtraInfo: dw_extra_info,
            },
        },
    }
}

fn keybd_event(
    flags: KEYBD_EVENT_FLAGS,
    vk: VIRTUAL_KEY,
    scan: ScanCode,
    dw_extra_info: usize,
) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0, /* Always set it to 0 (see https://web.archive.org/web/20231004113147/https://devblogs.microsoft.com/oldnewthing/20121101-00/?p=6193) */
                dwExtraInfo: dw_extra_info,
            },
        },
    }
}

impl Mouse for Enigo {
    // Sends a button event to the X11 server via `XTest` extension
    fn button(&mut self, button: Button, direction: Direction) -> InputResult<()> {
        debug!("\x1b[93mbutton(button: {button:?}, direction: {direction:?})\x1b[0m");
        let mut input = vec![];
        let button_no = match button {
            Button::Back => 1,
            Button::Forward => 2,
            _ => 0,
        };
        if direction == Direction::Click || direction == Direction::Press {
            let mouse_event_flag = match button {
                Button::Left => MOUSEEVENTF_LEFTDOWN,
                Button::Middle => MOUSEEVENTF_MIDDLEDOWN,
                Button::Right => MOUSEEVENTF_RIGHTDOWN,
                Button::Back | Button::Forward => MOUSEEVENTF_XDOWN,
                Button::ScrollUp => return self.scroll(-1, Axis::Vertical),
                Button::ScrollDown => return self.scroll(1, Axis::Vertical),
                Button::ScrollLeft => return self.scroll(-1, Axis::Horizontal),
                Button::ScrollRight => return self.scroll(1, Axis::Horizontal),
            };
            input.push(mouse_event(
                mouse_event_flag,
                button_no,
                0,
                0,
                self.dw_extra_info,
            ));
        }
        if direction == Direction::Click || direction == Direction::Release {
            let mouse_event_flag = match button {
                Button::Left => MOUSEEVENTF_LEFTUP,
                Button::Middle => MOUSEEVENTF_MIDDLEUP,
                Button::Right => MOUSEEVENTF_RIGHTUP,
                Button::Back | Button::Forward => MOUSEEVENTF_XUP,
                Button::ScrollUp
                | Button::ScrollDown
                | Button::ScrollLeft
                | Button::ScrollRight => {
                    info!(
                        "On Windows the mouse_up function has no effect when called with one of the Scroll buttons"
                    );
                    return Ok(());
                }
            };
            input.push(mouse_event(
                mouse_event_flag,
                button_no,
                0,
                0,
                self.dw_extra_info,
            ));
        }
        send_input(&input)
    }

    fn move_mouse(&mut self, x: i32, y: i32, coordinate: Coordinate) -> InputResult<()> {
        debug!("\x1b[93mmove_mouse(x: {x:?}, y: {y:?}, coordinate:{coordinate:?})\x1b[0m");
        // Keep per-monitor DPI awareness active through `SendInput` so Windows
        // does not DPI-virtualize absolute virtual-desktop coordinates on
        // processes without a DPI-aware manifest.
        let _dpi_guard = (coordinate == Coordinate::Abs).then(ThreadDpiAwarenessGuard::per_monitor);
        let (flags, x, y) = if coordinate == Coordinate::Abs {
            // Map physical virtual desktop coordinates onto 0..=65535 across
            // all monitors using MOUSEEVENTF_VIRTUALDESK.
            // See https://learn.microsoft.com/en-us/windows/win32/api/winuser/ns-winuser-mouseinput
            let bounds = self.virtual_display()?;
            let (dx, dy) = normalize_virtual_desktop_coords(x, y, bounds)?;
            (
                MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                dx,
                dy,
            )
        } else if self.windows_subject_to_mouse_speed_and_acceleration_level {
            // Quote from documentation (http://web.archive.org/web/20241118235853/https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-mouse_event):
            // Relative mouse motion is subject to the settings for mouse speed
            // and acceleration level. An end user sets these values using the
            // Mouse application in Control Panel. An application obtains and
            // sets these values with the SystemParametersInfo function.
            //
            // The system applies two tests to the specified relative mouse
            // motion when applying acceleration. If the specified distance
            // along either the x or y axis is greater than the first mouse
            // threshold value, and the mouse acceleration level is not zero,
            // the operating system doubles the distance. If the
            // specified distance along either the x- or y-axis is greater than
            // the second mouse threshold value, and the mouse acceleration
            // level is equal to two, the operating system doubles the distance
            // that resulted from applying the first threshold test. It is thus
            // possible for the operating system to multiply
            // relatively-specified mouse motion along the x- or y-axis by up to
            // four times.
            //
            // Once acceleration has been applied, the system scales the
            // resultant value by the desired mouse speed. Mouse speed can range
            // from 1 (slowest) to 20 (fastest) and represents how much the
            // pointer moves based on the distance the mouse moves. The default
            // value is 10, which results in no additional modification to the
            // mouse motion.
            debug!(
                "\x1b[93mRelative mouse move is subject to mouse speed and acceleration level\x1b[0m"
            );
            (MOUSEEVENTF_MOVE, x, y)
        } else {
            // Instead of moving the mouse by a relative amount, we calculate
            // the resulting location and move it to the absolute location so it
            // is not subject to mouse speed and acceleration levels
            debug!(
                "\x1b[93mRelative mouse move is NOT subject to mouse speed and acceleration level\x1b[0m"
            );
            let (current_x, current_y) = self.location()?;
            return self.move_mouse(current_x + x, current_y + y, Coordinate::Abs);
        };
        let input = mouse_event(flags, 0, x, y, self.dw_extra_info);
        send_input(&[input])
    }

    // Sends a scroll event to the X11 server via `XTest` extension
    fn scroll(&mut self, length: i32, axis: Axis) -> InputResult<()> {
        debug!("\x1b[93mscroll(length: {length:?}, axis: {axis:?})\x1b[0m");
        // One logical wheel click is WHEEL_DELTA (120).
        let delta = length
            .checked_mul(WHEEL_DELTA as i32)
            .ok_or(InputError::InvalidInput(
                "scroll length is too large for MOUSEEVENTF_WHEEL",
            ))?;
        self.scroll_wheel(delta, axis)
    }

    fn smooth_scroll(&mut self, length: i32, axis: Axis) -> InputResult<()> {
        debug!("\x1b[93msmooth_scroll(length: {length:?}, axis: {axis:?})\x1b[0m");
        // High-resolution wheel delta (https://learn.microsoft.com/en-us/windows/win32/inputdev/wm-mousewheel).
        // Values smaller than WHEEL_DELTA (120) are a fraction of a notch.
        // Whether that produces finer scrolling depends on the target app: some
        // accumulate correctly, some ignore |delta| < 120, some treat any
        // non-zero delta as a full notch.
        self.scroll_wheel(length, axis)
    }

    /// Returns the main display size in physical pixels.
    ///
    /// Uses a temporary per-monitor DPI awareness thread context so the values
    /// are not virtualized when the process itself is not DPI aware.
    fn main_display(&self) -> InputResult<(i32, i32)> {
        debug!("\x1b[93mmain_display()\x1b[0m");
        // GetSystemMetrics returns virtualized values unless the thread is DPI
        // aware
        let _dpi_guard = ThreadDpiAwarenessGuard::per_monitor();
        let w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
        let h = unsafe { GetSystemMetrics(SM_CYSCREEN) };
        if w == 0 || h == 0 {
            // Last error does not contain information about why there was an
            // issue so it is not used here
            Err(InputError::Simulate(
                "could not get the dimensions of the screen",
            ))
        } else {
            Ok((w, h))
        }
    }

    fn monitors(&self) -> InputResult<Vec<Monitor>> {
        debug!("\x1b[93mmonitors()\x1b[0m");
        let _dpi_guard = ThreadDpiAwarenessGuard::per_monitor();
        let mut monitors: Vec<Monitor> = Vec::new();
        let lparam = LPARAM((&raw mut monitors) as isize);
        let ok = unsafe { EnumDisplayMonitors(None, None, Some(monitor_enum_proc), lparam) };
        if !ok.as_bool() || monitors.is_empty() {
            return Err(InputError::Simulate("could not enumerate display monitors"));
        }
        // Keep the primary monitor first while preserving relative order.
        monitors.sort_by_key(|m| !m.is_primary);
        Ok(monitors)
    }

    fn virtual_display(&self) -> InputResult<Rect> {
        debug!("\x1b[93mvirtual_display()\x1b[0m");
        let _dpi_guard = ThreadDpiAwarenessGuard::per_monitor();
        let x = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
        let y = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
        let width = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) };
        let height = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) };
        if width <= 0 || height <= 0 {
            Err(InputError::Simulate(
                "could not get the dimensions of the virtual desktop",
            ))
        } else {
            Ok(Rect::new(x, y, width, height))
        }
    }

    /// Returns the cursor location in physical pixels.
    ///
    /// Uses a temporary per-monitor DPI awareness thread context so the values
    /// are not virtualized when the process itself is not DPI aware.
    fn location(&self) -> InputResult<(i32, i32)> {
        debug!("\x1b[93mlocation()\x1b[0m");
        // GetCursorPos returns virtualized values unless the thread is DPI
        // aware
        let _dpi_guard = ThreadDpiAwarenessGuard::per_monitor();
        let mut point = POINT { x: 0, y: 0 };
        if unsafe { GetCursorPos(&raw mut point) }.is_ok() {
            Ok((point.x, point.y))
        } else {
            Err(InputError::Simulate(
                "could not get the current mouse location",
            ))
        }
    }
}

impl Keyboard for Enigo {
    fn fast_text(&mut self, _text: &str) -> InputResult<Option<()>> {
        Ok(None)
    }

    /// Enter the whole text string instead of entering individual keys
    /// This is much faster if you type longer text at the cost of keyboard
    /// shortcuts not getting recognized
    fn text(&mut self, text: &str) -> InputResult<()> {
        debug!("\x1b[93mtext(text: {text})\x1b[0m");
        if text.is_empty() {
            return Ok(()); // Nothing to simulate.
        }
        let mut buffer = [0; 2]; // A buffer of length 2 is large enough to encode any char in utf16

        let mut input = Vec::with_capacity(2 * text.len()); // Each char needs at least one event to press and one to release it
        for c in text.chars() {
            // Enter special characters as keys
            match c {
                '\n' => self.queue_key(&mut input, Key::Return, Direction::Click)?,
                '\r' => { // TODO: What is the correct key to type here?
                }
                '\t' => self.queue_key(&mut input, Key::Tab, Direction::Click)?,
                '\0' => Err(InputError::InvalidInput("the text contained a null byte"))?,
                _ => (),
            }

            self.queue_char(&mut input, c, &mut buffer);
        }
        send_input(&input)
    }

    /// Sends a key event to the X11 server via `XTest` extension
    fn key(&mut self, key: Key, direction: Direction) -> InputResult<()> {
        debug!("\x1b[93mkey(key: {key:?}, direction: {direction:?})\x1b[0m");
        let mut input = Vec::with_capacity(2);

        self.queue_key(&mut input, key, direction)?;
        send_input(&input)?;

        match direction {
            Direction::Press => {
                debug!("added the key {key:?} to the held keys");
                self.held.0.push(key);
                // TODO: Make it work that they can get released with the raw
                // function as well
            }
            Direction::Release => {
                debug!("removed the key {key:?} from the held keys");
                self.held.0.retain(|&k| k != key);
                // TODO: Make it work that they can get released with the raw
                // function as well
            }
            Direction::Click => (),
        }

        Ok(())
    }

    fn raw(&mut self, scan: u16, direction: Direction) -> InputResult<()> {
        debug!("\x1b[93mraw(scan: {scan:?}, direction: {direction:?})\x1b[0m");
        let mut input = vec![];

        let vk = VIRTUAL_KEY(Enigo::translate_key(scan, MAPVK_VSC_TO_VK_EX)?); // translate scan code to virtual key

        let mut keyflags = KEYEVENTF_SCANCODE;
        if Enigo::is_extended_key_sc(scan) {
            keyflags |= KEYEVENTF_EXTENDEDKEY;
        }

        if direction == Direction::Click || direction == Direction::Press {
            input.push(keybd_event(keyflags, vk, scan, self.dw_extra_info));
        }
        if direction == Direction::Click || direction == Direction::Release {
            input.push(keybd_event(
                keyflags | KEYEVENTF_KEYUP,
                vk,
                scan,
                self.dw_extra_info,
            ));
        }

        send_input(&input)?;

        match direction {
            Direction::Press => {
                debug!("added the key {scan:?} to the held keys");
                self.held.1.push(scan);
                // TODO: Make it work that they can get released with the key
                // function as well
            }
            Direction::Release => {
                debug!("removed the key {scan:?} from the held keys");
                self.held.1.retain(|&k| k != scan);
                // TODO: Make it work that they can get released with the key
                // function as well
            }
            Direction::Click => (),
        }

        Ok(())
    }
}

impl Enigo {
    /// Create a new Enigo struct to establish the connection to simulate input
    /// with the specified settings
    ///
    /// # Errors
    /// Have a look at the documentation of `NewConError` to see under which
    /// conditions an error will be returned.
    pub fn new(settings: &Settings) -> Result<Self, NewConError> {
        let Settings {
            windows_dw_extra_info: dw_extra_info,
            release_keys_when_dropped,
            windows_subject_to_mouse_speed_and_acceleration_level,
            ..
        } = settings;

        let held = (vec![], vec![]);

        debug!("\x1b[93mconnection established on windows\x1b[0m");

        Ok(Self {
            held,
            release_keys_when_dropped: *release_keys_when_dropped,
            dw_extra_info: dw_extra_info.unwrap_or(crate::EVENT_MARKER as usize),
            windows_subject_to_mouse_speed_and_acceleration_level:
                *windows_subject_to_mouse_speed_and_acceleration_level,
            _phantom: std::marker::PhantomData,
        })
    }

    pub(crate) fn get_keyboard_layout() -> HKL {
        let current_window_thread_id =
            unsafe { GetWindowThreadProcessId(GetForegroundWindow(), None) };
        unsafe { GetKeyboardLayout(current_window_thread_id) }
    }

    fn scroll_wheel(&self, delta: i32, axis: Axis) -> InputResult<()> {
        let input = match axis {
            Axis::Horizontal => mouse_event(MOUSEEVENTF_HWHEEL, delta, 0, 0, self.dw_extra_info),
            // Invert vertical so positive length scrolls down, matching other
            // platforms.
            Axis::Vertical => mouse_event(MOUSEEVENTF_WHEEL, -delta, 0, 0, self.dw_extra_info),
        };
        send_input(&[input])
    }

    /// Generic function to translate between virtual keys and scan codes
    fn translate_key(input: u16, map_type: MAP_VIRTUAL_KEY_TYPE) -> InputResult<u16> {
        let layout = Some(Enigo::get_keyboard_layout());

        // Call MapVirtualKeyExW using the provided map_type and input
        match unsafe { MapVirtualKeyExW(input.into(), map_type, layout) }.try_into() {
            Ok(output) => {
                if output == 0 {
                    warn!(
                        "The result for the input {input:?} is zero. This usually means there was no mapping"
                    );
                }
                Ok(output)
            }
            Err(e) => {
                error!("{e:?}");
                Err(InputError::InvalidInput("result did not fit into u16"))
            }
        }
    }

    fn queue_key(
        &mut self,
        input_queue: &mut Vec<INPUT>,
        key: Key,
        direction: Direction,
    ) -> InputResult<()> {
        let Ok(vk) = VIRTUAL_KEY::try_from(key) else {
            if let Key::Unicode(c) = key {
                warn!("Unable to enter the key as a virtual key.");
                warn!("Falling back to entering it as text.");
                let mut buffer = [0; 2]; // A buffer of length 2 is large enough to encode any char in utf16
                self.queue_char(input_queue, c, &mut buffer);
                return Ok(());
            }
            return Err(InputError::Mapping(
                "This should never happen. There is a bug in the implementation".to_string(),
            ));
        };
        let scan = Enigo::translate_key(vk.0, MAPVK_VK_TO_VSC_EX)?; // Translate virtual key to scan code

        let mut keyflags = KEYBD_EVENT_FLAGS::default();

        // TODO: Check if this is needed
        //       We have a virtual key and a scan code at the end anyways
        if let Key::Unicode(_) = key {
            keyflags |= KEYEVENTF_SCANCODE;
        }

        if Enigo::is_extended_key(key) {
            keyflags |= KEYEVENTF_EXTENDEDKEY;
        }

        if direction == Direction::Click || direction == Direction::Press {
            input_queue.push(keybd_event(keyflags, vk, scan, self.dw_extra_info));
        }
        if direction == Direction::Click || direction == Direction::Release {
            input_queue.push(keybd_event(
                keyflags | KEYEVENTF_KEYUP,
                vk,
                scan,
                self.dw_extra_info,
            ));
        }

        Ok(())
    }

    fn queue_char(&mut self, input_queue: &mut Vec<INPUT>, character: char, buffer: &mut [u16; 2]) {
        // Windows uses uft-16 encoding. We need to check
        // for variable length characters. As such some
        // characters can be 32 bit long and those are
        // encoded in what is called high and low surrogates.
        // Each are 16 bit wide and need to be sent after
        // another to the SendInput function
        let result = character.encode_utf16(buffer);
        for &utf16_surrogate in &*result {
            input_queue.push(keybd_event(
                // No need to check if it is an extended key because we only
                // enter unicode chars here
                KEYEVENTF_UNICODE,
                // Must be zero
                VIRTUAL_KEY(0),
                utf16_surrogate,
                self.dw_extra_info,
            ));
            input_queue.push(keybd_event(
                // No need to check if it is an extended key because we only
                // enter unicode chars here
                KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                // Must be zero
                VIRTUAL_KEY(0),
                // TODO: Double check if this could also be utf16_surrogate (I
                // think it doesn't make a difference)
                result[0],
                self.dw_extra_info,
            ));
        }
    }

    /// Returns a list of all currently pressed keys
    pub fn held(&mut self) -> (Vec<Key>, Vec<ScanCode>) {
        self.held.clone()
    }

    /// Returns the value that enigo's events are marked with
    #[must_use]
    pub fn get_marker_value(&self) -> usize {
        self.dw_extra_info
    }

    /// Returns true if the scan code represents an extended key.
    /// Extended keys have the prefix 0xE0 (or 0xE1).
    fn is_extended_key_sc(scan_code: u16) -> bool {
        let high = (scan_code >> 8) as u8;
        high == 0xE0 || high == 0xE1
    }

    /// Returns true if the key is an extended key (i.e., requires the
    /// `KEYEVENTF_EXTENDEDKEY` flag when injecting input).
    ///
    /// This is based on Microsoft’s official extended key documentation:
    /// <https://learn.microsoft.com/en-us/windows/win32/inputdev/about-keyboard-input#extended-key-flag>
    //
    // This function is based on Microsoft’s documentation and reference tables.
    // It cannot be tested against Windows APIs reliably.
    fn is_extended_key(key: Key) -> bool {
        match key {
            // Navigation cluster keys (arrows, Insert, Delete, Home, End,
            // PageUp, PageDown) share virtual key codes with the numpad keys.
            // To simulate them correctly, KEYEVENTF_EXTENDEDKEY must be set.
            // Without it, Windows might interpret the keystroke as coming from
            // the numpad, causing unexpected behavior (e.g., Shift+Arrow may
            // act like Shift+NumPad8 depending on NumLock state).
            Key::RMenu
            | Key::RControl
            | Key::UpArrow
            | Key::DownArrow
            | Key::LeftArrow
            | Key::RightArrow
            | Key::Insert
            | Key::Delete
            | Key::Home
            | Key::End
            | Key::PageUp
            | Key::PageDown
            | Key::Numlock
            | Key::PrintScr
            | Key::Snapshot
            | Key::Divide
            | Key::NumpadEnter
            | Key::Pause => true,
            _ => false,
        }
    }
}

impl Drop for Enigo {
    // Release the held keys before the connection is dropped
    fn drop(&mut self) {
        if !self.release_keys_when_dropped {
            return;
        }
        let (held_keys, held_keycodes) = self.held();
        for key in held_keys {
            if self.key(key, Direction::Release).is_err() {
                error!("unable to release {key:?}");
            }
        }
        for keycode in held_keycodes {
            if self.raw(keycode, Direction::Release).is_err() {
                error!("unable to release {keycode:?}");
            }
        }
        debug!("released all held keys");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip_floor(dx: i32, origin: i32, extent: i32) -> i32 {
        origin + ((i64::from(dx) * i64::from(extent)) / 65_536) as i32
    }

    fn round_trip_round(dx: i32, origin: i32, extent: i32) -> i32 {
        origin + ((i64::from(dx) * i64::from(extent - 1) + 32_767) / 65_535) as i32
    }

    #[test]
    fn normalize_single_monitor_every_pixel() {
        let bounds = Rect::new(0, 0, 1920, 1080);
        for x in 0..bounds.width {
            let (dx, _) = normalize_virtual_desktop_coords(x, 0, bounds).unwrap();
            assert_eq!(round_trip_floor(dx, bounds.x, bounds.width), x);
            assert_eq!(round_trip_round(dx, bounds.x, bounds.width), x);
        }
        for y in 0..bounds.height {
            let (_, dy) = normalize_virtual_desktop_coords(0, y, bounds).unwrap();
            assert_eq!(round_trip_floor(dy, bounds.y, bounds.height), y);
            assert_eq!(round_trip_round(dy, bounds.y, bounds.height), y);
        }
    }

    #[test]
    fn normalize_multi_monitor_negative_origin() {
        // Left monitor (-1920..0) + Primary (0..2560), plus top monitor (-1080..0)
        let bounds = Rect::new(-1920, -1080, 4480, 2520);
        for x in [-1920, -1919, -960, -1, 0, 1, 1280, 2558, 2559] {
            let (dx, _) = normalize_virtual_desktop_coords(x, 0, bounds).unwrap();
            assert_eq!(round_trip_floor(dx, bounds.x, bounds.width), x);
            assert_eq!(round_trip_round(dx, bounds.x, bounds.width), x);
        }
        for y in [-1080, -1079, -540, -1, 0, 1, 720, 1438, 1439] {
            let (_, dy) = normalize_virtual_desktop_coords(0, y, bounds).unwrap();
            assert_eq!(round_trip_floor(dy, bounds.y, bounds.height), y);
            assert_eq!(round_trip_round(dy, bounds.y, bounds.height), y);
        }
    }

    #[test]
    fn normalize_clamps_out_of_bounds_and_extremes() {
        let bounds = Rect::new(-1920, 0, 3840, 1080);
        let (dx_min, dy_min) =
            normalize_virtual_desktop_coords(i32::MIN, i32::MIN, bounds).unwrap();
        assert_eq!(round_trip_floor(dx_min, bounds.x, bounds.width), -1920);
        assert_eq!(round_trip_floor(dy_min, bounds.y, bounds.height), 0);

        let (dx_max, dy_max) =
            normalize_virtual_desktop_coords(i32::MAX, i32::MAX, bounds).unwrap();
        assert_eq!(round_trip_floor(dx_max, bounds.x, bounds.width), 1919);
        assert_eq!(round_trip_floor(dy_max, bounds.y, bounds.height), 1079);
    }

    #[test]
    fn normalize_rejects_invalid_bounds() {
        assert!(normalize_virtual_desktop_coords(0, 0, Rect::new(0, 0, 0, 1080)).is_err());
        assert!(normalize_virtual_desktop_coords(0, 0, Rect::new(0, 0, 1920, -1)).is_err());
    }
}
