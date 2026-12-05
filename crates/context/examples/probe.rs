//! Developer probe: capture a window and print what the engine sees.
//!
//! Usage:
//!   cargo run -p rightclick-context --example probe
//!   cargo run -p rightclick-context --example probe -- --pid 1234
//!   cargo run -p rightclick-context --example probe -- --title Notepad --out notepad
//!
//! Options: --pid N, --title TEXT, --budget MS, --out PREFIX,
//!          --no-image, --no-ocr, --redact

use std::time::Instant;

use rightclick_context::context;
use rightclick_context::foreground;
use rightclick_context::model::CaptureOptions;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let pid = arg(&args, "--pid").and_then(|value| value.parse::<u32>().ok());
    let title = arg(&args, "--title");
    let budget = arg(&args, "--budget")
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(300);
    let out = arg(&args, "--out").unwrap_or_else(|| "probe".to_string());
    let include_image = !args.iter().any(|arg| arg == "--no-image");
    let ocr = !args.iter().any(|arg| arg == "--no-ocr");
    let redact = args.iter().any(|arg| arg == "--redact");

    let info = if let Some(pid) = pid {
        foreground::find_window_by_pid(pid)
    } else if let Some(title) = title {
        foreground::find_window_by_title(&title)
    } else {
        foreground::window_info(foreground::foreground_window())
    };

    let Some(info) = info else {
        eprintln!("no matching window found");
        std::process::exit(1);
    };

    if args.iter().any(|arg| arg == "--focus") {
        let focused = foreground::focus_window(info.hwnd);
        println!("focus    : {}", if focused { "ok" } else { "failed" });
    }

    println!(
        "window   : hwnd=0x{:X} pid={} app={} ({}) title={:?}",
        info.hwnd, info.pid, info.app, info.app_name, info.title
    );
    println!(
        "bounds   : {},{} {}x{}",
        info.left,
        info.top,
        info.width(),
        info.height()
    );

    let options = CaptureOptions {
        include_image,
        ocr,
        force_ocr: args.iter().any(|arg| arg == "--force-ocr"),
        redact,
        denylist: Vec::new(),
        uia_budget_ms: budget,
    };

    let started = Instant::now();
    let topmost = args.iter().any(|arg| arg == "--topmost");
    if topmost {
        foreground::set_topmost(info.hwnd, true);
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    let captured = context::capture_window(info.hwnd, &options);
    if topmost {
        foreground::set_topmost(info.hwnd, false);
    }

    match captured {
        Ok(capture) => {
            let context = &capture.context;
            println!("elapsed  : {} ms", started.elapsed().as_millis());
            println!(
                "timings  : info={}ms uia={}ms ocr={}ms capture={}ms redact={}ms encode={}ms total={}ms",
                context.timings.info_ms,
                context.timings.uia_ms,
                context.timings.ocr_ms,
                context.timings.capture_ms,
                context.timings.redact_ms,
                context.timings.encode_ms,
                context.timings.total_ms
            );
            println!(
                "content  : source={:?} nodes={} chars={} ocr_chars={} redactions={}",
                context.text_source,
                context.timings.uia_nodes,
                context.timings.text_chars,
                context.timings.ocr_chars,
                context.redactions
            );
            println!("url      : {:?}", context.url);
            println!("selection: {:?}", context.selection);
            println!(
                "image    : raw {}x{}, thumb {} KB",
                context.width,
                context.height,
                capture
                    .thumb_jpeg
                    .as_ref()
                    .map(|image| image.len())
                    .unwrap_or(0)
                    / 1024
            );

            let _ = std::fs::write(format!("{out}.txt"), &context.visible_text);
            if let Some(image) = &capture.image {
                if let Some(jpeg) = rightclick_context::capture::encode_jpeg(image, 1280, 80) {
                    let _ = std::fs::write(format!("{out}.jpg"), &jpeg);
                }
            }

            let preview: String = context.visible_text.chars().take(1200).collect::<String>();
            println!("--- text preview ---");
            println!("{preview}");
        }
        Err(error) => {
            eprintln!("capture failed: {error}");
            std::process::exit(2);
        }
    }
}

fn arg(args: &[String], key: &str) -> Option<String> {
    args.iter()
        .position(|value| value == key)
        .and_then(|index| args.get(index + 1))
        .cloned()
}
