//! Portable copies contain only the website pins the user chose to back up.
use super::{files, platform, same_website, Ui, MAX_PINS};
use crate::{storage, workspace::persist_rows};
use serde::{Deserialize, Serialize};
use std::{fs, io::Read, path::Path};
use windows_sys::Win32::{
    Foundation::SYSTEMTIME, System::SystemInformation::GetLocalTime,
    UI::WindowsAndMessaging::{MessageBoxW, MB_ICONWARNING, MB_OK},
};

const AUTO: &str = "quick_link_backup";
const MAX_BYTES: u64 = 256 * 1024;

#[derive(Serialize, Deserialize, PartialEq, Debug)]
struct Link {
    name: String,
    url: String,
}

#[derive(Serialize, Deserialize)]
struct Backup {
    version: u32,
    links: Vec<Link>,
}

fn links(rows: &[Vec<String>]) -> Vec<Link> {
    let mut pins: Vec<_> = rows.iter()
        .filter(|row| row.get(2).is_some_and(|kind| kind == "web"))
        .collect();
    pins.sort_by_key(|row| super::row_rank(row));
    pins.into_iter().map(|row| Link { name: row[1].clone(), url: row[0].clone() }).collect()
}

fn current(ui: &Ui) -> Vec<Link> {
    links(ui.records.get("quick").map_or(&[], Vec::as_slice))
}

fn automatic_id(ui: &Ui) -> Option<&str> {
    let id = ui.records.get(AUTO)?.first()?.first()?;
    (id.len() == 19 && id.bytes().all(|b| b.is_ascii_digit() || b == b'-')).then_some(id)
}

pub(crate) fn enabled(ui: &Ui) -> bool {
    automatic_id(ui).is_some()
}

fn timestamp() -> String {
    let mut t = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut t); }
    format!("{:04}{:02}{:02}-{:02}{:02}{:02}-{:03}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds)
}

fn filename(id: &str, automatic: bool) -> String {
    let kind = if automatic { "auto" } else { "copy" };
    format!("Quick Access links ({kind}) {id}.json")
}

fn write(path: &Path, links: Vec<Link>, replace: bool) -> Result<(), String> {
    let data = serde_json::to_vec_pretty(&Backup { version: 1, links }).map_err(|e| e.to_string())?;
    storage::write_atomic(path, &data, replace)
}

pub(crate) fn save_copy(ui: &Ui) -> Result<String, String> {
    let pins = current(ui);
    if pins.is_empty() { return Err("Pin a website in Quick Access first.".into()); }
    let name = filename(&timestamp(), false);
    write(&files::location(ui).join(&name), pins, false)?;
    Ok(format!("Saved {name} in your saved files folder."))
}

pub(crate) fn toggle(ui: &mut Ui) -> Result<String, String> {
    if enabled(ui) {
        persist_rows(ui, AUTO, Vec::clear)?;
        return Ok("Automatic backup stopped. Your last copy is still in Saved files.".into());
    }
    // Each activation starts a new file so a fresh profile cannot overwrite
    // the very backup the user is trying to recover.
    let id = timestamp();
    let path = files::location(ui).join(filename(&id, true));
    write(&path, current(ui), false)?;
    if let Err(e) = persist_rows(ui, AUTO, |rows| *rows = vec![vec![id]]) {
        let _ = fs::remove_file(path);
        return Err(e);
    }
    Ok("Automatic backup is on. The file updates when your links change.".into())
}

// Called only after the encrypted profile commit succeeds. An unavailable
// backup drive must not prevent local edits or roll them back.
pub(in crate::workspace) fn refresh(ui: &Ui, previous: &[Vec<String>]) {
    let Some(id) = automatic_id(ui) else { return };
    let pins = current(ui);
    if pins == links(previous) { return; }
    let path = files::location(ui).join(filename(id, true));
    if let Err(e) = write(&path, pins, true) {
        let message = format!("Buddy saved your changes locally but could not update the link backup. Check the Saved files folder and save a copy.\n\n{e}");
        if ui.isolated { ui.error(&message); return; }
        unsafe {
            MessageBoxW(ui.hwnd.0, platform::wide(message).as_ptr(), platform::wide("Quick Access").as_ptr(), MB_OK | MB_ICONWARNING);
        }
    }
}

fn read(path: &Path) -> Result<Backup, String> {
    let mut data = Vec::new();
    fs::File::open(path).and_then(|f| f.take(MAX_BYTES + 1).read_to_end(&mut data))
        .map_err(|e| e.to_string())?;
    if data.len() as u64 > MAX_BYTES { return Err("This link backup is too large.".into()); }
    let backup: Backup = serde_json::from_slice(&data).map_err(|_| "Choose a Buddy link backup (.json).")?;
    if backup.version != 1 || backup.links.len() > MAX_PINS {
        return Err("Unsupported Quick Access link backup.".into());
    }
    Ok(backup)
}

fn merge(rows: &[Vec<String>], backup: Backup) -> Result<Vec<Vec<String>>, String> {
    let mut additions = Vec::new();
    for link in backup.links {
        if !files::valid_url(&link.url) || link.name.chars().any(char::is_control) || link.name.chars().count() > 120 {
            return Err("Invalid website or name in the backup. No links were added.".into());
        }
        let pin = super::pin(&[], None, false, &link.url, &link.name)?;
        let duplicate = rows.iter().chain(&additions).any(|row| {
            row.get(2).is_some_and(|k| k == "web") && same_website(&row[0], &pin[0])
        });
        if !duplicate { additions.push(pin); }
    }
    if rows.len() + additions.len() > MAX_PINS {
        let extra = rows.len() + additions.len() - MAX_PINS;
        let noun = if extra == 1 { "shortcut" } else { "shortcuts" };
        return Err(format!("Remove {extra} {noun} to restore all links. No links were added."));
    }
    Ok(additions)
}

fn restore(ui: &mut Ui, path: &Path) -> Result<String, String> {
    let new = merge(ui.records.get("quick").map_or(&[], Vec::as_slice), read(path)?)?;
    let count = new.len();
    if count == 0 { return Ok("No new links to restore.".into()); }
    persist_rows(ui, "quick", |rows| rows.extend(new))?;
    Ok(if count == 1 { "Restored 1 link.".into() } else { format!("Restored {count} links.") })
}

pub(crate) fn choose_restore(ui: &mut Ui) -> Result<String, String> {
    let Some(path) = platform::choose_links(ui.hwnd.0, &files::location(ui))? else { return Ok(String::new()) };
    restore(ui, &path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{storage::Records, workspace::{card_action, quick}};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetDlgItem, SendMessageW, BM_CLICK};

    fn link(url: &str) -> Link {
        Link { name: "Example".into(), url: url.into() }
    }

    #[test]
    fn only_websites_round_trip_in_shelf_order() {
        let rows: Vec<Vec<String>> = serde_json::from_str(r#"[
            ["https://example.org/Path?q=ABC#here","Résumé","web","","3"],
            ["private.exe","Work","app","","0"],
            ["https://news.example.org/","News","web","","1"]
        ]"#).unwrap();
        let data = serde_json::to_string(&Backup { version: 1, links: links(&rows) }).unwrap();
        assert!(!data.contains("private.exe"));
        let restored = merge(&[], serde_json::from_str(&data).unwrap()).unwrap();
        assert_eq!(restored, [rows[2][..3].to_vec(), rows[0][..3].to_vec()]);
    }

    #[test]
    fn restore_keeps_existing_names_and_validates_the_entire_set() {
        let existing = vec![vec!["https://example.org".into(), "Keep".into(), "web".into()]];
        let batch = || Backup { version: 1, links: vec![
            link("https://EXAMPLE.ORG/"), link("https://example.org/A"),
            link("https://example.org/A"), link("https://example.org/a"),
        ] };
        let restored = merge(&existing, batch()).unwrap();
        assert_eq!(restored.len(), 2);
        assert_eq!(restored[0][0], "https://example.org/A");
        assert!(merge(&vec![existing[0].clone(); MAX_PINS - 1], batch()).is_err());
        for url in ["file:///bad.exe", "javascript:alert(1)", "bare.example", "https://bad:0"] {
            let mut bad = batch();
            bad.links.push(link(url));
            assert!(merge(&existing, bad).is_err());
        }
    }

    #[test]
    fn invalid_or_oversized_files_and_collisions_are_safe() {
        let path = std::env::temp_dir().join(format!("buddy-links-{}-{}.json", std::process::id(), timestamp()));
        let invalid = br#"{"version":2,"links":[]}"#;
        storage::write_atomic(&path, invalid, false).unwrap();
        assert!(write(&path, vec![], false).is_err());
        assert_eq!(fs::read(&path).unwrap(), invalid);
        assert!(read(&path).is_err());
        fs::write(&path, "broken").unwrap();
        assert!(read(&path).is_err());
        fs::write(&path, vec![b' '; MAX_BYTES as usize + 1]).unwrap();
        assert!(read(&path).is_err());
        fs::remove_file(path).unwrap();
    }

    #[test]
    #[ignore = "uses a private Windows desktop and test profile"]
    fn link_backups_survive_edits_relocation_and_profile_loss() {
        crate::island_capture_test::with_workflow_window(|dir, hwnd| {
            crate::with_ui(|ui| {
                assert!(!enabled(ui));
                assert!(save_copy(ui).is_err());
                quick::save_pin(ui, None, false, "example.org", "First").unwrap();
                assert!(!files::location(ui).exists());
                ui.navigate("settings");
            });
            unsafe {
                let tabs = GetDlgItem(hwnd, 3210);
                let click = |button| { SendMessageW(button, BM_CLICK, 0, 0); };
                click(GetDlgItem(tabs, 3205));
                let control = |id| GetDlgItem(GetDlgItem(hwnd, 3211), id);
                assert_eq!(crate::ui::window_text(control(3247), 64), "Save a copy");
                assert_eq!(crate::ui::window_text(control(3249), 64), "Restore links…");
                click(control(3247));
                click(control(3248));
                assert_eq!(crate::ui::window_text(control(3248), 64), "Turn off");
            }
            crate::with_ui(|ui| {
                let root = files::location(ui);
                let copy = fs::read_dir(&root).unwrap().flatten().map(|e| e.path())
                    .find(|path| path.to_string_lossy().contains("(copy)")).unwrap();
                ui.records = storage::load(dir).unwrap();
                let name = filename(automatic_id(ui).unwrap(), true);
                assert_eq!(read(&root.join(&name)).unwrap().links, read(&copy).unwrap().links);
                quick::save_pin(ui, Some(0), false, "example.org", "Changed").unwrap();
                quick::save_pin(ui, None, false, "example.org/help", "Help").unwrap();
                quick::reorder(ui, &[("quick", 0), ("quick", 1)], 1, 0).unwrap();
                let pins = read(&root.join(&name)).unwrap().links;
                assert_eq!(pins[0].name, "Help");
                assert_eq!(pins[1].name, "Changed");
                assert_eq!(read(&copy).unwrap().links[0].name, "First");

                let destination = dir.join("new");
                fs::create_dir(&destination).unwrap();
                files::relocate(ui, destination).unwrap();
                let moved = files::location(ui).join(&name);
                card_action(ui, "quick", Some(1), "remove").unwrap();
                assert_eq!(read(&moved).unwrap().links.len(), 1);
                assert_eq!(read(&root.join(&name)).unwrap().links.len(), 2);
                // A failed profile commit never leaks an unsaved change into the backup.
                ui.read_error = Some("Test profile unavailable".into());
                assert!(quick::save_pin(ui, Some(0), false, "example.org", "Unsaved").is_err());
                ui.read_error = None;
                assert_eq!(read(&moved).unwrap().links[0].name, "Changed");

                // Block replacement while keeping the existing backup readable.
                use std::os::windows::fs::OpenOptionsExt;
                let lock = fs::OpenOptions::new().read(true).share_mode(1).open(&moved).unwrap();
                quick::save_pin(ui, Some(0), false, "example.org", "Local").unwrap();
                drop(lock);
                assert_eq!(storage::load(dir).unwrap()["quick"][0][1], "Local");
                assert_eq!(read(&moved).unwrap().links[0].name, "Changed");
                toggle(ui).unwrap();
                card_action(ui, "quick", Some(0), "remove").unwrap();
                assert_eq!(read(&moved).unwrap().links.len(), 1);

                ui.records = Records::new();
                restore(ui, &root.join(name)).unwrap();
                restore(ui, &copy).unwrap();
                assert_eq!(links(&storage::load(dir).unwrap()["quick"]), pins);
                assert!(!enabled(ui));
            });
        });
    }
}
