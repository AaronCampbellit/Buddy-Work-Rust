//! Drive the real process through Buddy's line protocol without publishing a device.
use serde_json::Value;
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

#[test]
fn edit_freeze_rollback_and_stop() {
    let exe = std::env::var_os("BUDDY_TEST_HOST")
        .unwrap_or_else(|| env!("CARGO_BIN_EXE_BuddyCameraHost").into());
    let mut child = Command::new(exe)
        .args(["--offline", "640", "360", "30", "1"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn().unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let mut command = |s: &str| -> Value {
        if !s.is_empty() {
            writeln!(input, "{s}").unwrap();
            input.flush().unwrap();
        }
        let mut line = String::new();
        output.read_line(&mut line).unwrap();
        assert!(line.len() < 4 * 1024 * 1024);
        serde_json::from_str(&line).unwrap()
    };
    assert_eq!(command("")["ok"], true);
    let file = std::env::temp_dir().join(format!("Buddy Rust {}.cfg", child.id()));
    let mut cfg = std::fs::File::create_new(&file).unwrap();
    write!(cfg, "{}", r#"4 0 35 15 30 65280 0 0 1581870 16777215 "" "" "Back soon" 1 2 16777215 255 "Presenter" 0 1 20 "" 0 0 -1 3 30 0 "" 1 0 0"#).unwrap();
    drop(cfg);
    let path = serde_json::to_string(&file).unwrap();
    let edit = format!("effects {path}");
    let raw = command("preview-camera");
    assert!(raw["preview"].as_str().unwrap().starts_with("data:image/bmp;base64,Qk"));
    assert_eq!(command(&format!("preview-draft {path} 0"))["ok"], true);
    assert_eq!(command(&edit)["ok"], true);
    std::thread::sleep(std::time::Duration::from_millis(150));
    assert_eq!(command("freeze")["state"], "frozen");
    let frame = command("preview");
    assert_eq!(frame["ok"], true);
    assert!(command("preview") == frame);
    std::fs::write(&file, "invalid").unwrap();
    let bad = command(&edit);
    std::fs::remove_file(file).unwrap();
    assert_eq!(bad["ok"], false);
    assert!(command("preview") == frame);
    assert_eq!(command("standby")["state"], "standby");
    assert!(command("preview") != frame);
    assert_eq!(command("resume")["ok"], true);
    assert_eq!(command("preview-clear")["ok"], true);
    assert_eq!(command("stop")["state"], "stopped");
    assert!(child.wait().unwrap().success());
}
