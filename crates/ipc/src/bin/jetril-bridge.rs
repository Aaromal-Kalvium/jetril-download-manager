use mdm_ipc::{Command, MAX_MESSAGE, SendError};
use std::io::{Read, Write};
use std::process::Stdio;
use std::time::{Duration, Instant};

const ORIGIN: &str = "chrome-extension://amaonhgmjcofafhbccphljcjeipeaagi/";

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Batch {
    links: Vec<String>,
}

fn read_batch(mut reader: impl Read) -> Option<Vec<String>> {
    let mut len = [0; 4];
    reader.read_exact(&mut len).ok()?;
    let size = u32::from_le_bytes(len) as usize;
    if !(1..=MAX_MESSAGE).contains(&size) {
        return None;
    }
    let mut data = vec![0; size];
    reader.read_exact(&mut data).ok()?;
    let Batch { links } = serde_json::from_slice(&data).ok()?;
    if links.is_empty()
        || links.len() > 5000
        || links.iter().any(|s| {
            s.len() > 16384
                || s.contains(char::is_control)
                || s.contains(char::is_whitespace)
                || !["https://", "http://", "magnet:?"]
                    .iter()
                    .any(|scheme| s.starts_with(scheme))
        })
    {
        return None;
    }
    Some(links)
}

fn deliver(links: Vec<String>) -> &'static str {
    let cmd = Command {
        browser_links: Some(links),
        ..Command::default()
    };
    let start = Instant::now();
    let mut launched = false;
    loop {
        match mdm_ipc::exchange(&cmd) {
            Ok(reply) => {
                return match reply.as_str() {
                    "review-open" => "accepted",
                    "review-rejected" => "rejected",
                    "ok" => "upgrade",
                    _ => "uncertain",
                };
            }
            // Never retry an ambiguous delivery. The editor may already have accepted it.
            Err(SendError::Refused(_)) => return "uncertain",
            Err(SendError::NotRunning(_)) if !launched => {
                let Ok(path) = std::env::current_exe() else {
                    return "offline";
                };
                if std::process::Command::new(path.with_file_name("Jetril.exe"))
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .is_err()
                {
                    return "offline";
                }
                launched = true;
            }
            Err(_) if start.elapsed() < Duration::from_secs(12) => {
                std::thread::sleep(Duration::from_millis(150))
            }
            Err(_) => return "offline",
        }
    }
}

fn main() -> std::io::Result<()> {
    if std::env::args_os().nth(1).as_deref() != Some(std::ffi::OsStr::new(ORIGIN)) {
        return Ok(());
    }
    let status = read_batch(std::io::stdin().lock()).map_or("invalid", deliver);
    let response = serde_json::json!({"status":status}).to_string();
    let mut out = std::io::stdout().lock();
    out.write_all(&(response.len() as u32).to_le_bytes())?;
    out.write_all(response.as_bytes())?;
    out.flush()
}

#[test]
fn accepts_only_bounded_link_lists() {
    fn frame(json: &[u8]) -> Vec<u8> {
        let mut data = (json.len() as u32).to_le_bytes().to_vec();
        data.extend(json);
        data
    }
    assert!(read_batch(&frame(br#"{"links":["https://example.org/"]}"#)[..]).is_some());
    for bad in [
        r#"{"links":[]}"#,
        r#"{"exit":true}"#,
        r#"{"links":["file:///test"]}"#,
        r#"{"links":["https://example.org/\nfoo"]}"#,
    ] {
        assert!(read_batch(&frame(bad.as_bytes())[..]).is_none());
    }
    assert!(read_batch(&[255, 255, 255, 255][..]).is_none());
    assert!(read_batch(&[100, 0, 0, 0, 1][..]).is_none());
}
