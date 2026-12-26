//! Enigo lets you simulate mouse and keyboard input-events as if they were
//! made by the actual hardware. It is available on Linux (X11), macOS and
//! Windows.
//!
//! It can be used for testing user interfaces on different platforms, building
//! remote control applications or just automating tasks for user interfaces
//! unaccessible by a public API or scripting language.
//!
//! This library is in an early alpha status, the API will change in
//! in the future.
//!
//! In order to use the library, you only have to know about three
//! things:
//! - [`Keyboard`] (trait): used to simulate a key click, enter text or
//!   something similar
//! - [`Mouse`] (trait): do something with the mouse or you find out the display
//!   size
//! - [`Enigo`] (struct): implements the two traits [`Keyboard`] and [`Mouse`]
//!
//! This crate previously included a simple DSL. This is no longer the case. In order to simplify the codebase and also allow serializing objects, you can now serialize and deserialize most enums and structs of this crate. You can use this instead of the DSL. This feature is hidden behind the `serde` feature. Have a look at the `serde` example to see how to use it to serialize Tokens in the [RON](https://crates.io/crates/ron) format.

//! # Examples
//! ```no_run
//! use enigo::{
//!     Button, Coordinate,
//!     Direction::{Click, Press, Release},
//!     Enigo, Key, Keyboard, Mouse, Settings,
//! };
//! let mut enigo = Enigo::new(&Settings::default()).unwrap();
//! // Paste
//! enigo.key(Key::Control, Press);
//! enigo.key(Key::Unicode('v'), Click);
//! enigo.key(Key::Control, Release);
//! // Do things with the mouse
//! enigo.move_mouse(500, 200, Coordinate::Abs);
//! enigo.button(Button::Left, Press);
//! enigo.move_mouse(100, 100, Coordinate::Rel);
//! enigo.button(Button::Left, Release);
//! // Enter text
//! enigo.text("hello world");
//! ```

#![deny(clippy::pedantic)]
#![allow(clippy::cast_lossless)]
#![allow(clippy::cast_possible_truncation)]
#![allow(clippy::cast_possible_wrap)]
#![allow(clippy::cast_sign_loss)]
#![allow(deprecated)]
#![cfg_attr(docsrs, feature(doc_cfg))]

use std::{
    error::Error,
    fmt::{self, Display, Formatter},
};

use log::{debug, error};
#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

#[cfg(test)]
use strum_macros::EnumIter;

/// This crate contains the [`crate::agent::Token`] struct and the
/// [`crate::agent::Agent`] trait. A token is an instruction for the [`Enigo`]
/// struct to do something. If you want Enigo to simulate input, you then have
/// to tell the enigo struct to [`crate::agent::Agent::execute`] the token. Have
/// a look at the `serde` example if you'd like to read some code to see how it
/// works.
pub mod agent;

#[cfg_attr(all(unix, not(target_os = "macos")), path = "linux/mod.rs")]
#[cfg_attr(target_os = "macos", path = "macos/mod.rs")]
#[cfg_attr(target_os = "windows", path = "win/mod.rs")]
mod platform;
pub use platform::Enigo;

mod keycodes;
/// Contains the available keycodes
pub use keycodes::Key;

/// Arbitrary value to be able to distinguish events created by enigo
pub const EVENT_MARKER: u32 = 100;

/// Represents a mouse button and is used in e.g
/// [`Mouse::button`].
// Warning! If there are ANY CHANGES to this enum, we
// need to change the size of the array in the macOS implementation of the Enigo
// struct that stores the nth click for each Button
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(test, derive(EnumIter))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[doc(alias = "MouseButton")]
pub enum Button {
    /// Left mouse button
    #[cfg_attr(feature = "serde", serde(alias = "L"))]
    #[cfg_attr(feature = "serde", serde(alias = "l"))]
    #[default]
    Left,
    /// Middle mouse button
    #[cfg_attr(feature = "serde", serde(alias = "M"))]
    #[cfg_attr(feature = "serde", serde(alias = "m"))]
    Middle,
    /// Right mouse button
    #[cfg_attr(feature = "serde", serde(alias = "R"))]
    #[cfg_attr(feature = "serde", serde(alias = "r"))]
    Right,
    /// 4th mouse button. Typically performs the same function as `Browser_Back`
    #[cfg_attr(feature = "serde", serde(alias = "B"))]
    #[cfg_attr(feature = "serde", serde(alias = "b"))]
    Back,
    /// 5th mouse button. Typically performs the same function as
    /// `Browser_Forward`
    #[cfg_attr(feature = "serde", serde(alias = "F"))]
    #[cfg_attr(feature = "serde", serde(alias = "f"))]
    Forward,

    /// Scroll up button. It is better to use the
    /// [`Mouse::scroll`] method to scroll.
    #[cfg_attr(feature = "serde", serde(alias = "SU"))]
    #[cfg_attr(feature = "serde", serde(alias = "su"))]
    ScrollUp,
    /// Scroll down button. It is better to use the
    /// [`Mouse::scroll`] method to scroll.
    #[cfg_attr(feature = "serde", serde(alias = "SD"))]
    #[cfg_attr(feature = "serde", serde(alias = "sd"))]
    ScrollDown,
    /// Scroll left button. It is better to use the
    /// [`Mouse::scroll`] method to scroll.
    #[cfg_attr(feature = "serde", serde(alias = "SL"))]
    #[cfg_attr(feature = "serde", serde(alias = "sl"))]
    ScrollLeft,
    /// Scroll right button. It is better to use the
    /// [`Mouse::scroll`] method to scroll.
    #[cfg_attr(feature = "serde", serde(alias = "SR"))]
    #[cfg_attr(feature = "serde", serde(alias = "sr"))]
    ScrollRight,
}

impl fmt::Debug for Enigo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Enigo")
    }
}

/// The direction of a key or button
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Direction {
    #[cfg_attr(feature = "serde", serde(alias = "P"))]
    #[cfg_attr(feature = "serde", serde(alias = "p"))]
    #[cfg_attr(feature = "serde", serde(alias = "Pressed"))]
    #[cfg_attr(feature = "serde", serde(alias = "pressed"))]
    Press,
    #[cfg_attr(feature = "serde", serde(alias = "R"))]
    #[cfg_attr(feature = "serde", serde(alias = "r"))]
    #[cfg_attr(feature = "serde", serde(alias = "Released"))]
    #[cfg_attr(feature = "serde", serde(alias = "released"))]
    Release,
    /// Equivalent to a press followed by a release
    #[cfg_attr(feature = "serde", serde(alias = "C"))]
    #[cfg_attr(feature = "serde", serde(alias = "c"))]
    #[cfg_attr(feature = "serde", serde(alias = "Clicked"))]
    #[cfg_attr(feature = "serde", serde(alias = "clicked"))]
    #[default]
    Click,
}

#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
/// Specifies the axis for scrolling
pub enum Axis {
    #[cfg_attr(feature = "serde", serde(alias = "H"))]
    #[cfg_attr(feature = "serde", serde(alias = "h"))]
    Horizontal,
    #[cfg_attr(feature = "serde", serde(alias = "V"))]
    #[cfg_attr(feature = "serde", serde(alias = "v"))]
    #[default]
    Vertical,
}

#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
/// Specifies if a coordinate is relative or absolute
pub enum Coordinate {
    #[doc(alias = "Absolute")]
    #[cfg_attr(feature = "serde", serde(alias = "A"))]
    #[cfg_attr(feature = "serde", serde(alias = "a"))]
    #[default]
    Abs,
    #[doc(alias = "Relative")]
    #[cfg_attr(feature = "serde", serde(alias = "R"))]
    #[cfg_attr(feature = "serde", serde(alias = "r"))]
    Rel,
}

/// Axis-aligned rectangle in virtual desktop coordinates.
///
/// `x` and `y` may be negative when a monitor is positioned to the left of or
/// above the primary display.
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Rect {
    /// Left edge in virtual desktop coordinates.
    pub x: i32,
    /// Top edge in virtual desktop coordinates.
    pub y: i32,
    /// Width in coordinate-space units.
    pub width: i32,
    /// Height in coordinate-space units.
    pub height: i32,
}

impl Rect {
    /// Creates a new rectangle from its top-left corner and dimensions.
    #[must_use]
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Returns the exclusive right edge (`x + width`, saturating on overflow).
    #[must_use]
    pub const fn right(&self) -> i32 {
        self.x.saturating_add(self.width)
    }

    /// Returns the exclusive bottom edge (`y + height`, saturating on
    /// overflow).
    #[must_use]
    pub const fn bottom(&self) -> i32 {
        self.y.saturating_add(self.height)
    }

    /// Returns `true` if `(x, y)` lies inside `[self.x, self.right())` x
    /// `[self.y, self.bottom())`.
    #[must_use]
    pub const fn contains(&self, x: i32, y: i32) -> bool {
        if self.width <= 0 || self.height <= 0 {
            return false;
        }
        let x64 = x as i64;
        let y64 = y as i64;
        let left = self.x as i64;
        let top = self.y as i64;
        let right = left + self.width as i64;
        let bottom = top + self.height as i64;
        x64 >= left && x64 < right && y64 >= top && y64 < bottom
    }

    /// Translates coordinates local to this rectangle's top-left corner into
    /// global virtual desktop coordinates.
    #[must_use]
    pub const fn to_global(&self, local_x: i32, local_y: i32) -> (i32, i32) {
        (
            self.x.saturating_add(local_x),
            self.y.saturating_add(local_y),
        )
    }

    /// Translates global virtual desktop coordinates into coordinates local to
    /// this rectangle's top-left corner.
    #[must_use]
    pub const fn to_local(&self, global_x: i32, global_y: i32) -> (i32, i32) {
        (
            global_x.saturating_sub(self.x),
            global_y.saturating_sub(self.y),
        )
    }

    /// Returns the smallest rectangle that encloses both `self` and `other`.
    #[must_use]
    pub fn union(self, other: Self) -> Self {
        let min_x = i64::from(self.x).min(i64::from(other.x));
        let min_y = i64::from(self.y).min(i64::from(other.y));
        let max_x = (i64::from(self.x) + i64::from(self.width.max(0)))
            .max(i64::from(other.x) + i64::from(other.width.max(0)));
        let max_y = (i64::from(self.y) + i64::from(self.height.max(0)))
            .max(i64::from(other.y) + i64::from(other.height.max(0)));
        Self {
            x: i32::try_from(min_x).unwrap_or(i32::MIN),
            y: i32::try_from(min_y).unwrap_or(i32::MIN),
            width: i32::try_from(max_x - min_x).unwrap_or(i32::MAX),
            height: i32::try_from(max_y - min_y).unwrap_or(i32::MAX),
        }
    }

    /// Returns the bounding rectangle enclosing all rectangles in `rects`, or
    /// `None` if `rects` is empty.
    #[must_use]
    pub fn bounding_box<I: IntoIterator<Item = Self>>(rects: I) -> Option<Self> {
        rects.into_iter().reduce(Self::union)
    }
}

/// Information about a single display monitor in the virtual desktop.
///
/// Coordinates (`x`, `y`, `width`, `height`) use the same coordinate space
/// accepted by [`Mouse::move_mouse`] (with [`Coordinate::Abs`]) and returned
/// by [`Mouse::location`]:
/// - **Windows:** physical pixels (per-monitor DPI aware).
/// - **macOS:** Quartz global display coordinates (logical points); multiply by
///   `scale_factor` to convert to Retina backing pixels.
/// - **Linux X11 (`x11rb`):** X11 root window pixels from `RandR`.
/// - **Linux Wayland / `libei`:** compositor output coordinates.
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[derive(Debug, Clone, PartialEq)]
#[doc(alias = "Display")]
#[doc(alias = "Screen")]
pub struct Monitor {
    /// Platform-specific identifier for this monitor within the session.
    pub id: u64,
    /// OS or connector name of the monitor, if available (e.g.
    /// `\\.\DISPLAY1` on Windows or `DP-1` on Linux).
    pub name: Option<String>,
    /// X coordinate of the monitor's top-left corner in virtual desktop space.
    /// May be negative when positioned to the left of the primary monitor.
    pub x: i32,
    /// Y coordinate of the monitor's top-left corner in virtual desktop space.
    /// May be negative when positioned above the primary monitor.
    pub y: i32,
    /// Width of the monitor in coordinate-space units.
    pub width: i32,
    /// Height of the monitor in coordinate-space units.
    pub height: i32,
    /// Whether this is the primary (main) display.
    pub is_primary: bool,
    /// Display DPI scale factor (e.g. `1.0` for 100%, `1.5` for 150%, `2.0`
    /// for 200% / macOS Retina).
    pub scale_factor: f64,
}

impl Monitor {
    /// Returns this monitor's bounding rectangle in virtual desktop space.
    #[must_use]
    pub const fn bounds(&self) -> Rect {
        Rect::new(self.x, self.y, self.width, self.height)
    }

    /// Returns `true` if global virtual desktop point `(x, y)` lies inside
    /// this monitor.
    #[must_use]
    pub const fn contains(&self, x: i32, y: i32) -> bool {
        self.bounds().contains(x, y)
    }

    /// Translates coordinates local to this monitor's top-left corner into
    /// global virtual desktop coordinates suitable for [`Mouse::move_mouse`]
    /// with [`Coordinate::Abs`].
    #[must_use]
    pub const fn to_global(&self, local_x: i32, local_y: i32) -> (i32, i32) {
        self.bounds().to_global(local_x, local_y)
    }

    /// Translates global virtual desktop coordinates into coordinates local to
    /// this monitor's top-left corner.
    #[must_use]
    pub const fn to_local(&self, global_x: i32, global_y: i32) -> (i32, i32) {
        self.bounds().to_local(global_x, global_y)
    }
}

/// Contains functions to simulate key presses/releases and to input text.
///
/// For entering text, the [`Keyboard::text`] function is best.
/// If you want to enter a key without having to worry about the layout or the
/// keymap, use the [`Keyboard::key`] function. If you want a
/// specific (physical) key to be pressed (e.g WASD for games), use the
/// [`Keyboard::raw`] function. The resulting keysym will depend
/// on the layout/keymap.
#[doc(alias = "KeyboardControllable")]
pub trait Keyboard {
    /// Do not use this directly. Use the [`Keyboard::text`] function.
    ///
    /// Enter the whole text string instead of entering individual keys
    /// This is much faster if you type longer text at the cost of keyboard
    /// shortcuts not getting recognized.
    ///
    /// # Errors
    /// Have a look at the documentation of [`InputError`] to see under which
    /// conditions an error will be returned.
    #[doc(hidden)]
    fn fast_text(&mut self, text: &str) -> InputResult<Option<()>>;

    /// Enter the text
    /// Use a fast method to enter the text, if it is available. You can use
    /// unicode here like: ❤️. This works regardless of the current keyboard
    /// layout. You cannot use this function for entering shortcuts or
    /// something similar. For shortcuts, use the
    /// [`Keyboard::key`] method instead.
    ///
    /// # Errors
    /// The text should not contain any NULL bytes (`\0`). Have a look at the
    /// documentation of [`InputError`] to see under which other conditions an
    /// error will be returned.
    #[doc(alias = "key_sequence")]
    fn text(&mut self, text: &str) -> InputResult<()> {
        if text.is_empty() {
            debug!("The text to enter was empty");
            return Ok(()); // Nothing to simulate.
        }

        // Fall back to entering single keys if no fast text entry is available
        let fast_text_res = self.fast_text(text);
        match fast_text_res {
            Ok(Some(())) => {
                debug!("fast text entry was successful");
                Ok(())
            }
            Ok(None) => {
                debug!("fast text entry not available. Trying to enter individual letters now");
                for c in text.chars() {
                    self.key(Key::Unicode(c), Direction::Click)?;
                }
                Ok(())
            }
            Err(e) => {
                error!("{e}");
                Err(e)
            }
        }
    }

    /// Sends an individual key event. It will enter the keysym (virtual key).
    /// Have a look at the [`Keyboard::raw`] function, if you
    /// want to enter a keycode.
    ///
    /// Some of the keys are specific to a platform.
    ///
    /// # Errors
    /// Have a look at the documentation of [`InputError`] to see under which
    /// conditions an error will be returned.
    #[doc(alias = "key_down", alias = "key_up", alias = "key_click")]
    fn key(&mut self, key: Key, direction: Direction) -> InputResult<()>;

    /// Sends a raw keycode. The keycode may or may not be mapped on the current
    /// layout. You have to make sure of that yourself. This can be useful if
    /// you want to simulate a press regardless of the layout (WASD on video
    /// games). Have a look at the [`Keyboard::key`] function,
    /// if you just want to enter a specific key and don't want to worry about
    /// the layout/keymap. Windows only: If you want to enter the keycode
    /// (scancode) of an extended key, you need to set the high byte for the
    /// extended key too. You can for example do: `enigo.raw(0xE01D,
    /// Direction::Click) to simulate RControl`
    ///
    /// # Errors
    /// Have a look at the documentation of [`InputError`] to see under which
    /// conditions an error will be returned.
    #[doc(alias = "Key::Raw")]
    fn raw(&mut self, keycode: u16, direction: Direction) -> InputResult<()>;
}

/// Contains functions to control the mouse and to inspect the displays.
/// Enigo uses a cartesian coordinate system for specifying coordinates. The
/// origin `(0, 0)` is located in the top-left corner of the primary display,
/// with positive values extending down and to the right. On multi-monitor
/// setups, secondary monitors arranged to the left of or above the primary
/// display have negative `x` or `y` coordinates in virtual desktop space (on
/// X11, the root desktop origin is `(0, 0)` and monitors are laid out with
/// non-negative coordinates). The same coordinate system is used for
/// [`Mouse::move_mouse`], [`Mouse::location`], [`Mouse::monitors`], and
/// [`Mouse::virtual_display`].
#[doc(alias = "MouseControllable")]
pub trait Mouse {
    /// Sends an individual mouse button event. You can use this for example to
    /// simulate a click of the left mouse key. Some of the buttons are specific
    /// to a platform.
    ///
    /// # Errors
    /// Have a look at the documentation of [`InputError`] to see under which
    /// conditions an error will be returned.
    #[doc(alias = "mouse_down", alias = "mouse_up", alias = "mouse_click")]
    fn button(&mut self, button: Button, direction: Direction) -> InputResult<()>;

    /// Move the mouse cursor to the specified x and y coordinates.
    ///
    /// You can specify absolute coordinates in the virtual desktop or relative
    /// offsets from the current position.
    ///
    /// If you use absolute coordinates, `(0, 0)` is the top-left corner of the
    /// primary display (or the virtual root on X11). Moving down increases `y`
    /// and moving right increases `x`. Coordinates on secondary monitors may
    /// exceed the primary display's dimensions or be negative when a monitor
    /// is positioned to the left of or above the primary display. Use
    /// [`Mouse::monitors`] or [`Mouse::move_mouse_on_monitor`] to target a
    /// specific monitor.
    ///
    /// If you use relative coordinates, a positive x value moves the mouse
    /// cursor `x` pixels to the right. A negative value for `x` moves the mouse
    /// cursor to the left. A positive value of y moves the mouse cursor down, a
    /// negative one moves the mouse cursor up.
    ///
    /// # Errors
    /// Have a look at the documentation of [`InputError`] to see under which
    /// conditions an error will be returned.
    #[doc(alias = "mouse_move_to", alias = "mouse_move_relative")]
    fn move_mouse(&mut self, x: i32, y: i32, coordinate: Coordinate) -> InputResult<()>;

    /// Send a mouse scroll event
    ///
    /// # Arguments
    /// * `axis` - The axis to scroll on
    /// * `length` - Number of 15° (click) rotations of the mouse wheel to
    ///   scroll. How many lines will be scrolled depends on the current setting
    ///   of the operating system.
    ///
    /// With [`Axis::Vertical`], a positive length will result in scrolling down
    /// and negative ones up. With [`Axis::Horizontal`], a positive length
    /// will result in scrolling to the right and negative ones to the left
    ///
    /// # Errors
    /// Have a look at the documentation of [`InputError`] to see under which
    /// conditions an error will be returned.
    #[doc(alias = "mouse_scroll_x", alias = "mouse_scroll_y")]
    fn scroll(&mut self, length: i32, axis: Axis) -> InputResult<()>;

    /// Smooth scroll using pixel-based or high-resolution scrolling
    ///
    /// This function provides finer scrolling than [`Mouse::scroll`].
    ///
    /// Units depend on the platform; prefer the finest scroll the backend
    /// supports:
    /// - **macOS / libei / `xdg_desktop` / Wayland:** pixels / logical pixels
    ///   (continuous axis; Wayland uses `AxisSource::Continuous`)
    /// - **Windows:** high-resolution wheel delta where [`WHEEL_DELTA`](https://learn.microsoft.com/en-us/windows/win32/inputdev/wm-mousewheel)
    ///   (`120`) equals one notch — the finest injection Windows exposes via
    ///   `SendInput` (not true pixels)
    /// - **Linux X11 only:** not supported; returns an error.
    ///
    /// **Windows caveat:** whether a value smaller than 120 actually produces
    /// finer scrolling depends on the target application. Apps that handle
    /// high-resolution wheels correctly will scroll smoothly; apps that ignore
    /// `|delta| < 120` may not scroll at all; apps that only check the sign of
    /// the delta may treat any non-zero value as a full notch.
    ///
    /// # Arguments
    /// * `length` - Scroll amount. Positive values scroll down/right, negative
    ///   values scroll up/left.
    /// * `axis` - The axis to scroll along (Horizontal or Vertical)
    ///
    /// # Errors
    /// Have a look at the documentation of [`InputError`] to see under which
    /// conditions an error will be returned.
    #[doc(alias = "mouse_smooth_scroll_x", alias = "mouse_smooth_scroll_y")]
    fn smooth_scroll(&mut self, _length: i32, _axis: Axis) -> InputResult<()> {
        Err(InputError::Simulate(
            "smooth scrolling is not supported by this platform or protocol",
        ))
    }

    /// Get the (width, height) of the main display in pixels.
    ///
    /// On Windows, the size is reported in physical pixels. Enigo temporarily
    /// switches the calling thread to per-monitor DPI awareness for the query,
    /// so the result does not depend on the process DPI awareness mode.
    ///
    /// For multi-monitor layouts, see [`Mouse::monitors`] and
    /// [`Mouse::virtual_display`].
    ///
    /// # Errors
    /// Have a look at the documentation of [`InputError`] to see under which
    /// conditions an error will be returned.
    #[doc(alias = "main_display_size")]
    fn main_display(&self) -> InputResult<(i32, i32)>;

    /// Returns all active monitors in the virtual desktop, with the primary
    /// monitor first when known.
    ///
    /// Each [`Monitor`] reports its origin `(x, y)`, dimensions `(width,
    /// height)`, primary flag, and DPI `scale_factor` in the same coordinate
    /// space used by [`Mouse::move_mouse`] and [`Mouse::location`].
    ///
    /// # Errors
    /// Returns [`InputError::Simulate`] if the active platform or protocol
    /// cannot enumerate monitors or reports no active displays.
    #[doc(alias = "displays", alias = "screens")]
    fn monitors(&self) -> InputResult<Vec<Monitor>> {
        Err(InputError::Simulate(
            "listing monitors is not supported by this platform or protocol",
        ))
    }

    /// Returns the bounding [`Rect`] spanning all active monitors in the
    /// virtual desktop.
    ///
    /// The returned rectangle's `x` and `y` may be negative when a secondary
    /// monitor is placed to the left of or above the primary display.
    ///
    /// # Errors
    /// Have a look at the documentation of [`InputError`] to see under which
    /// conditions an error will be returned.
    #[doc(alias = "virtual_screen", alias = "desktop_bounds")]
    fn virtual_display(&self) -> InputResult<Rect> {
        if let Ok(monitors) = self.monitors()
            && let Some(bounds) = Rect::bounding_box(monitors.iter().map(Monitor::bounds))
        {
            return Ok(bounds);
        }
        let (width, height) = self.main_display()?;
        Ok(Rect::new(0, 0, width, height))
    }

    /// Returns the monitor containing virtual desktop point `(x, y)`, or
    /// `None` if the point does not lie on any active monitor.
    ///
    /// # Errors
    /// Returns any error produced by [`Mouse::monitors`].
    fn monitor_at(&self, x: i32, y: i32) -> InputResult<Option<Monitor>> {
        Ok(self.monitors()?.into_iter().find(|m| m.contains(x, y)))
    }

    /// Moves the mouse cursor to `(x, y)` relative to the top-left corner of
    /// the monitor with the given `monitor_id` (from [`Monitor::id`]).
    ///
    /// # Errors
    /// Returns [`InputError::InvalidInput`] if no active monitor matches
    /// `monitor_id` or if the translated global coordinates overflow `i32`, or
    /// any error from [`Mouse::monitors`] / [`Mouse::move_mouse`].
    #[doc(alias = "move_mouse_to_display")]
    fn move_mouse_on_monitor(&mut self, monitor_id: u64, x: i32, y: i32) -> InputResult<()> {
        let monitor = self
            .monitors()?
            .into_iter()
            .find(|m| m.id == monitor_id)
            .ok_or(InputError::InvalidInput("monitor id not found"))?;
        let global_x = monitor.x.checked_add(x).ok_or(InputError::InvalidInput(
            "x coordinate overflows virtual desktop space",
        ))?;
        let global_y = monitor.y.checked_add(y).ok_or(InputError::InvalidInput(
            "y coordinate overflows virtual desktop space",
        ))?;
        self.move_mouse(global_x, global_y, Coordinate::Abs)
    }

    /// Get the location of the mouse in pixels
    ///
    /// On Windows, the position is reported in physical pixels. Enigo
    /// temporarily switches the calling thread to per-monitor DPI awareness for
    /// the query, so the result does not depend on the process DPI awareness
    /// mode.
    ///
    /// # Errors
    /// Have a look at the documentation of [`InputError`] to see under which
    /// conditions an error will be returned.
    #[doc(alias = "mouse_location")]
    fn location(&self) -> InputResult<(i32, i32)>;
}

pub type InputResult<T> = Result<T, InputError>;

/// Error when simulating input
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum InputError {
    /// Mapping a keycode to a keysym failed
    Mapping(String),
    /// Unmapping a keycode failed
    Unmapping(String),
    /// There was no space to map any keycodes
    NoEmptyKeycodes,
    /// There was an error with the protocol
    Simulate(&'static str),
    /// The input you want to simulate is invalid
    /// This happens for example if you want to enter text that contains NULL
    /// bytes (`\0`)
    InvalidInput(&'static str),
}

impl Display for InputError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let string = match self {
            InputError::Mapping(e) => format!("error when mapping keycode to keysym: ({e})"),
            InputError::Unmapping(e) => format!("error when unmapping keysym: ({e})"),
            InputError::NoEmptyKeycodes => {
                "there were no empty keycodes that could be used".to_string()
            }
            InputError::Simulate(e) => format!("simulating input failed: ({e})"),
            InputError::InvalidInput(e) => format!("you tried to simulate invalid input: ({e})"),
        };
        write!(f, "{string}")
    }
}

impl Error for InputError {}

/// Error when establishing a new connection
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NewConError {
    /// Error while creating the connection
    EstablishCon(&'static str),
    /// The application does not have the permission to simulate input
    NoPermission,
    /// Error when receiving a reply
    Reply,
    /// The keymap is full, so there was no space to map any keycodes to keysyms
    NoEmptyKeycodes,
}

impl Display for NewConError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let string = match self {
            NewConError::EstablishCon(e) => format!("no connection could be established: ({e})"),
            NewConError::NoPermission => {
                "the application does not have the permission to simulate input".to_string()
            }
            NewConError::Reply => {
                "there was an error with the reply from the display server. this should not happen"
                    .to_string()
            }
            NewConError::NoEmptyKeycodes => {
                "there were no empty keycodes that could be used".to_string()
            }
        };
        write!(f, "{string}")
    }
}

impl Error for NewConError {}

/// Settings for creating the Enigo struct and it's behavior
#[allow(dead_code)] // It is not dead code on other platforms
#[allow(clippy::struct_excessive_bools)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Settings {
    /// Display name to connect to when using Linux X11
    pub x11_display: Option<String>,
    /// Display name to connect to when using Linux Wayland
    pub wayland_display: Option<String>,
    /// Arbitrary value to be able to distinguish events created by enigo
    /// All events will be marked with this value in the dwExtraInfo field
    pub windows_dw_extra_info: Option<usize>,
    /// Arbitrary value to be able to distinguish events created by enigo
    /// All events will be marked with this value in the
    /// `EVENT_SOURCE_USER_DATA` field
    pub event_source_user_data: Option<i64>,
    /// Set this to true if you want all held keys to get released when Enigo
    /// gets dropped. The default is true.
    pub release_keys_when_dropped: bool,
    /// Open a prompt to ask the user for the permission to simulate input if
    /// they are missing. This only works on macOS. The default is true.
    pub open_prompt_to_get_permissions: bool,
    /// The simulated input is independent from the pressed keys on the
    /// physical keyboard. This only works on macOS.
    /// The default is true. If the Shift key for example is pressed,
    /// following simulated input will not be capitalized.
    pub independent_of_keyboard_state: bool,
    /// If this is set to true, the relative mouse motion will be subject to the
    /// settings for mouse speed and acceleration level. An end user sets
    /// these values using the Mouse application in Control Panel. An
    /// application obtains and sets these values with the
    /// `windows::Win32::UI::WindowsAndMessaging::SystemParametersInfoA`
    /// function. The default value is false.
    pub windows_subject_to_mouse_speed_and_acceleration_level: bool,
    /// A restore token from a previous XDG `RemoteDesktop` portal session.
    /// When provided, the portal will attempt to restore the previous session
    /// without showing a permission dialog to the user. After connecting, call
    /// `Enigo::restore_token()` (requires the `platform_specific` feature) to
    /// get the new token (tokens rotate) and save it for next time. Only used
    /// by the libei and `xdg_desktop` backends on Linux.
    pub restore_token: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        debug!("using default settings");
        Self {
            x11_display: None,
            wayland_display: None,
            windows_dw_extra_info: None,
            event_source_user_data: None,
            release_keys_when_dropped: true,
            open_prompt_to_get_permissions: true,
            independent_of_keyboard_state: true,
            windows_subject_to_mouse_speed_and_acceleration_level: false,
            restore_token: None,
        }
    }
}

#[cfg(test)]
/// Module containing all the platform independent tests for the traits
mod tests;

#[cfg(test)]
mod multi_monitor_unit_tests {
    use super::*;
    use crate::agent::{Agent, Token};

    struct MockMouse {
        monitors: Vec<Monitor>,
        moved_to: Option<(i32, i32, Coordinate)>,
    }

    impl Keyboard for MockMouse {
        fn fast_text(&mut self, _text: &str) -> InputResult<Option<()>> {
            Ok(Some(()))
        }
        fn key(&mut self, _key: Key, _direction: Direction) -> InputResult<()> {
            Ok(())
        }
        fn raw(&mut self, _keycode: u16, _direction: Direction) -> InputResult<()> {
            Ok(())
        }
    }

    impl Mouse for MockMouse {
        fn button(&mut self, _button: Button, _direction: Direction) -> InputResult<()> {
            Ok(())
        }
        fn move_mouse(&mut self, x: i32, y: i32, coordinate: Coordinate) -> InputResult<()> {
            self.moved_to = Some((x, y, coordinate));
            Ok(())
        }
        fn scroll(&mut self, _length: i32, _axis: Axis) -> InputResult<()> {
            Ok(())
        }
        fn main_display(&self) -> InputResult<(i32, i32)> {
            let primary = self
                .monitors
                .iter()
                .find(|m| m.is_primary)
                .ok_or(InputError::Simulate("no primary"))?;
            Ok((primary.width, primary.height))
        }
        fn monitors(&self) -> InputResult<Vec<Monitor>> {
            Ok(self.monitors.clone())
        }
        fn location(&self) -> InputResult<(i32, i32)> {
            Ok(self.moved_to.map_or((0, 0), |(x, y, _)| (x, y)))
        }
    }

    impl Agent for MockMouse {}

    fn sample_monitors() -> Vec<Monitor> {
        vec![
            Monitor {
                id: 1,
                name: Some("Primary".to_string()),
                x: 0,
                y: 0,
                width: 2560,
                height: 1440,
                is_primary: true,
                scale_factor: 1.5,
            },
            Monitor {
                id: 2,
                name: Some("Left".to_string()),
                x: -1920,
                y: 0,
                width: 1920,
                height: 1080,
                is_primary: false,
                scale_factor: 1.0,
            },
            Monitor {
                id: 3,
                name: Some("Top".to_string()),
                x: 0,
                y: -1080,
                width: 1920,
                height: 1080,
                is_primary: false,
                scale_factor: 2.0,
            },
        ]
    }

    #[test]
    fn rect_geometry_and_transforms() {
        let left = Rect::new(-1920, 0, 1920, 1080);
        assert_eq!(left.right(), 0);
        assert_eq!(left.bottom(), 1080);
        assert!(left.contains(-1920, 0));
        assert!(left.contains(-1, 1079));
        assert!(!left.contains(0, 0));
        assert!(!left.contains(-1921, 0));
        assert!(!left.contains(-100, 1080));
        assert_eq!(left.to_global(500, 300), (-1420, 300));
        assert_eq!(left.to_local(-1420, 300), (500, 300));

        let empty = Rect::new(0, 0, 0, 100);
        assert!(!empty.contains(0, 0));
    }

    #[test]
    fn rect_union_and_bounding_box() {
        assert_eq!(Rect::bounding_box(std::iter::empty()), None);

        let monitors = sample_monitors();
        let bounds = Rect::bounding_box(monitors.iter().map(Monitor::bounds)).unwrap();
        assert_eq!(bounds, Rect::new(-1920, -1080, 4480, 2520));
        assert_eq!(bounds.right(), 2560);
        assert_eq!(bounds.bottom(), 1440);
    }

    #[test]
    fn virtual_display_and_monitor_lookup() {
        let mock = MockMouse {
            monitors: sample_monitors(),
            moved_to: None,
        };
        assert_eq!(
            mock.virtual_display().unwrap(),
            Rect::new(-1920, -1080, 4480, 2520)
        );
        assert_eq!(mock.monitor_at(100, 100).unwrap().unwrap().id, 1);
        assert_eq!(mock.monitor_at(-500, 500).unwrap().unwrap().id, 2);
        assert_eq!(mock.monitor_at(100, -500).unwrap().unwrap().id, 3);
        // Dead-zone gap above the left monitor.
        assert_eq!(mock.monitor_at(-500, -500).unwrap(), None);
    }

    #[test]
    fn move_mouse_on_monitor_and_agent_token() {
        let mut mock = MockMouse {
            monitors: sample_monitors(),
            moved_to: None,
        };
        mock.move_mouse_on_monitor(2, 500, 300).unwrap();
        assert_eq!(mock.moved_to, Some((-1420, 300, Coordinate::Abs)));

        mock.execute(&Token::MoveMouseOnMonitor(3, 10, 20)).unwrap();
        assert_eq!(mock.moved_to, Some((10, -1060, Coordinate::Abs)));

        assert_eq!(
            mock.move_mouse_on_monitor(999, 0, 0),
            Err(InputError::InvalidInput("monitor id not found"))
        );
        assert!(matches!(
            mock.move_mouse_on_monitor(2, i32::MIN, 0),
            Err(InputError::InvalidInput(_))
        ));
    }

    #[cfg(feature = "serde")]
    #[test]
    fn serde_round_trip_monitor_and_token() {
        let monitor = &sample_monitors()[1];
        let json = serde_json::to_string(monitor).unwrap();
        let decoded: Monitor = serde_json::from_str(&json).unwrap();
        assert_eq!(&decoded, monitor);

        let token = Token::MoveMouseOnMonitor(2, 120, 340);
        let json = serde_json::to_string(&token).unwrap();
        let decoded: Token = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, token);
    }
}
