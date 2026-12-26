mod common;

use std::io::{self, Write};
use std::thread;
use std::time::Duration;

use enigo::{Monitor, Mouse};

struct Step {
    monitor: Monitor,
    label: &'static str,
    local_x: i32,
    local_y: i32,
}

fn build_steps(monitors: &[Monitor], centers_only: bool) -> Vec<Step> {
    let mut steps = Vec::new();

    // First visit the center of each monitor (primary first).
    for monitor in monitors {
        steps.push(Step {
            monitor: monitor.clone(),
            label: "Center",
            local_x: monitor.width / 2,
            local_y: monitor.height / 2,
        });
    }

    if centers_only {
        return steps;
    }

    // Then visit all four corners and the center of each monitor.
    for monitor in monitors {
        let max_x = (monitor.width - 1).max(0);
        let max_y = (monitor.height - 1).max(0);
        let corners = [
            ("Top-Left corner", 0, 0),
            ("Top-Right corner", max_x, 0),
            ("Bottom-Right corner", max_x, max_y),
            ("Bottom-Left corner", 0, max_y),
            ("Center", monitor.width / 2, monitor.height / 2),
        ];
        for (label, local_x, local_y) in corners {
            steps.push(Step {
                monitor: monitor.clone(),
                label,
                local_x,
                local_y,
            });
        }
    }

    steps
}

#[cfg(target_os = "windows")]
fn wait_for_space() -> bool {
    unsafe extern "C" {
        fn _getch() -> std::ffi::c_int;
    }
    loop {
        let ch = unsafe { _getch() };
        match ch {
            // Spacebar
            32 => return true,
            // 'q', 'Q', Esc, Ctrl+C
            113 | 81 | 27 | 3 => return false,
            _ => {}
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn wait_for_space() -> bool {
    let mut input = String::new();
    if io::stdin().read_line(&mut input).is_err() {
        return false;
    }
    !matches!(input.trim(), "q" | "Q")
}

fn main() {
    env_logger::try_init().ok();

    let args: Vec<String> = std::env::args().collect();
    let centers_only = args.iter().any(|a| a == "--centers-only");
    let auto_delay_ms = args.iter().position(|a| a == "--auto").map(|i| {
        args.get(i + 1)
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(1000)
    });

    let mut enigo = common::new_enigo();
    let monitors = enigo.monitors().expect("failed to enumerate monitors");
    let virtual_bounds = enigo
        .virtual_display()
        .expect("failed to query virtual display");

    println!("Virtual display: {virtual_bounds:?}");
    println!("Detected {} monitor(s):", monitors.len());
    for (idx, m) in monitors.iter().enumerate() {
        let role = if m.is_primary { "PRIMARY" } else { "secondary" };
        let name = m.name.as_deref().unwrap_or("<unnamed>");
        println!(
            "  [{idx}] {name} ({role}) id={} origin=({}, {}) size={}x{} scale={:.2}x",
            m.id, m.x, m.y, m.width, m.height, m.scale_factor
        );
    }
    println!();

    let steps = build_steps(&monitors, centers_only);

    if let Some(delay_ms) = auto_delay_ms {
        println!("Auto mode: stepping every {delay_ms} ms...");
    } else if cfg!(target_os = "windows") {
        println!("Interactive mode: press SPACE for each step, or Q / ESC to quit.");
    } else {
        println!("Interactive mode: press ENTER for each step, or Q + ENTER to quit.");
    }
    println!();

    for (idx, step) in steps.iter().enumerate() {
        let name = step.monitor.name.as_deref().unwrap_or("<unnamed>");
        let role = if step.monitor.is_primary {
            "PRIMARY"
        } else {
            "secondary"
        };
        let (global_x, global_y) = step.monitor.to_global(step.local_x, step.local_y);

        print!(
            "[{}/{}] Ready -> {name} ({role}) {} | local=({}, {}) global=({}, {}) ... ",
            idx + 1,
            steps.len(),
            step.label,
            step.local_x,
            step.local_y,
            global_x,
            global_y
        );
        let _ = io::stdout().flush();

        if let Some(delay_ms) = auto_delay_ms {
            thread::sleep(Duration::from_millis(delay_ms));
        } else if !wait_for_space() {
            println!("quit.");
            return;
        }

        enigo
            .move_mouse_on_monitor(step.monitor.id, step.local_x, step.local_y)
            .expect("failed to move mouse");
        // Give the OS a moment to update cursor coordinates before reading back.
        thread::sleep(Duration::from_millis(20));

        match enigo.location() {
            Ok((actual_x, actual_y)) => {
                let status = if (actual_x, actual_y) == (global_x, global_y) {
                    "OK"
                } else {
                    "MISMATCH"
                };
                println!("moved! location=({actual_x}, {actual_y}) [{status}]");
            }
            Err(e) => {
                println!("moved! (location unavailable: {e})");
            }
        }
    }

    println!("\nDone!");
}
