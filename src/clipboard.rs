use std::io::{self, Write};

use base64::Engine;

fn osc52(text: &str, tmux: bool) -> String {
    let b64 = base64::engine::general_purpose::STANDARD.encode(text);
    if tmux { format!("\x1bPtmux;\x1b\x1b]52;c;{b64}\x07\x1b\\") } else { format!("\x1b]52;c;{b64}\x07") }
}

pub fn copy(text: &str) -> io::Result<()> {
    if cfg!(test) {
        return Ok(());
    }
    let seq = osc52(text, std::env::var_os("TMUX").is_some());
    let mut out = io::stdout();
    out.write_all(seq.as_bytes())?;
    out.flush()
}

pub fn open_url(url: &str) -> Result<(), String> {
    if cfg!(test) {
        return Ok(());
    }
    let screen = ["DISPLAY", "WAYLAND_DISPLAY"].iter().any(|k| std::env::var_os(k).is_some());
    if cfg!(target_os = "linux") && !screen {
        return Err("no browser on this machine: scan the QR code or copy the link".into());
    }
    let (program, args): (&str, &[&str]) = if cfg!(target_os = "macos") {
        ("open", &[])
    } else if cfg!(windows) {
        ("rundll32", &["url.dll,FileProtocolHandler"])
    } else {
        ("xdg-open", &[])
    };
    let null = std::process::Stdio::null;
    let mut child = std::process::Command::new(program)
        .args(args)
        .arg(url)
        .stdin(null())
        .stdout(null())
        .stderr(null())
        .spawn()
        .map_err(|e| format!("{program}: {e}"))?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn sequences() {
        assert_eq!(super::osc52("hi", false), "\x1b]52;c;aGk=\x07");
        assert_eq!(super::osc52("hi", true), "\x1bPtmux;\x1b\x1b]52;c;aGk=\x07\x1b\\");
    }
}
