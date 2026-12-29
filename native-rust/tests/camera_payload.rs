//! Optional Windows integration check. Put this test executable next to the
//! packaged camera/ directory on a dev VM with the matching camera installed.
#[path = "../src/devices/helper.rs"]
mod helper;

use std::{thread, time::Duration};

#[test]
#[ignore = "requires a packaged payload and matching registered Windows source"]
fn packaged_camera_and_installed_host() -> Result<(), String> {
    let bundled = helper::installer()?;
    let installed = helper::installed()?;
    assert!(std::fs::read(&bundled).unwrap() == std::fs::read(&installed).unwrap());
    let check = helper::query(&bundled, &["--self-test-demand"], 45)?;
    assert_eq!(check["twoReaders"], true);

    let name = format!("Rust Integration {}", std::process::id());
    let mut input = helper::Producer::start(
        &installed, &["--test-green-input", "640", "480", "30", "1", &name]
    )?;
    helper::accepted(input.read(15)?)?;
    let inventory = helper::query(&installed, &["--list"], 15)?;
    let id = inventory["devices"].as_array().ok_or("Missing camera list")?.iter()
        .find(|camera| camera["name"].as_str().is_some_and(|label| label.starts_with(&name)))
        .and_then(|camera| camera["id"].as_str()).ok_or("Test input not found")?;
    let output_name = format!("Rust Integration Output {}", std::process::id());
    let mut producer = helper::Producer::start(&installed, &["--run", id, "-1", "", &output_name])?;
    helper::accepted(producer.read(15)?)?;
    let session = helper::CameraSession::new(producer);
    for _ in 0..50 {
        if session.send("status")?["state"] == "live" { break; }
        thread::sleep(Duration::from_millis(100));
    }
    assert!(session.alive());
    assert_eq!(session.send("status")?["state"], "live");
    assert!(session.send("preview-camera")?["preview"].as_str()
        .is_some_and(|s| s.starts_with("data:image/bmp;base64,Qk")));
    assert_eq!(session.send("freeze")?["state"], "frozen");
    let frozen = session.send("preview")?;
    assert!(frozen == session.send("preview")?);
    assert_eq!(session.send("standby")?["state"], "standby");
    assert!(frozen != session.send("preview")?);
    session.send("resume")?;
    session.close(false);
    input.close(false);
    Ok(())
}
