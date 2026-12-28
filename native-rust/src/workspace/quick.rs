//! Quick Access pins share a visual order with the file shelf. Source indices
//! always refer to the original collection, even while searching or sorting.
use super::{files, platform, Ui};
use crate::storage::Records;
use std::path::Path;

pub(crate) mod backup;

const MAX_PINS: usize = 16;
pub(crate) type Key = (&'static str, usize);

pub(crate) fn browse(ui: &Ui) -> Result<Option<String>, String> {
    Ok(platform::choose_files(ui.hwnd.0, false, true)?.into_iter().next()
        .map(|path| path.to_string_lossy().into_owned()))
}

fn unquote(input: &str) -> &str {
    let s = input.trim();
    s.strip_prefix('"').and_then(|s| s.strip_suffix('"')).unwrap_or(s)
}

pub(crate) fn suggestion(app: bool, input: &str) -> &str {
    let target = unquote(input);
    if app {
        return Path::new(target).file_stem().and_then(|s| s.to_str()).unwrap_or("");
    }
    let rest = target.split_once("://").map_or(target, |(_, rest)| rest);
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host.get(..4).is_some_and(|s| s.eq_ignore_ascii_case("www.")) { &host[4..] } else { host }
}

pub(crate) fn website(input: &str) -> Result<String, String> {
    let url = if input.contains("://") { input.to_owned() } else { format!("https://{input}") };
    let invalid = "Enter a website address such as example.com.";
    if !files::valid_url(&url) { return Err(invalid.into()); }
    let (scheme, rest) = url.split_once("://").ok_or(invalid)?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(end);
    let (host, port) = if authority.ends_with(']') { (authority, None) }
        else if let Some((host, port)) = authority.rsplit_once(':') { (host, Some(port)) }
        else { (authority, None) };
    let valid = if host.starts_with('[') && host.ends_with(']') {
        host[1..host.len()-1].parse::<std::net::Ipv6Addr>().is_ok()
    } else {
        host.split('.').all(|part| !part.is_empty() && !part.starts_with('-') && !part.ends_with('-')
            && part.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_')))
    };
    if !valid || port.is_some_and(|p| !p.bytes().all(|b| b.is_ascii_digit()) || p.parse::<u16>().unwrap_or(0)==0) {
        return Err(invalid.into());
    }
    Ok(format!("{}://{}{tail}", scheme.to_ascii_lowercase(), authority.to_ascii_lowercase()))
}

fn web_key(target: &str) -> &str {
    match target.strip_suffix('/') {
        Some(root) if root.split_once("://").is_some_and(|(_, rest)| !rest.contains(['/', '?', '#'])) => root,
        _ => target,
    }
}

fn same_website(old: &str, target: &str) -> bool {
    let old = website(old).unwrap_or_else(|_| old.to_owned());
    web_key(&old) == web_key(target)
}

fn pin(rows: &[Vec<String>], edit: Option<usize>, app: bool, input: &str, name: &str) -> Result<Vec<String>, String> {
    let target = if app {
        let path = Path::new(unquote(input));
        if !path.is_absolute() || !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("exe")) || !path.is_file() {
            return Err("Browse for an app or enter the full path to an existing .exe file.".into());
        }
        path.to_string_lossy().into_owned()
    } else { website(input.trim())? };
    let kind = if app { "app" } else { "web" };
    if edit.is_none() && rows.len() >= MAX_PINS {
        return Err("You have 16 shortcuts. Remove one to pin another.".into());
    }
    if edit.is_some_and(|i| rows.get(i).and_then(|r| r.get(2)).map(String::as_str) != Some(kind)) {
        return Err("This shortcut has changed. Please reopen it.".into());
    }
    for (i, row) in rows.iter().enumerate() {
        if Some(i) == edit || !row.get(2).is_some_and(|k| k == kind) { continue; }
        let Some(old) = row.first() else { continue };
        let duplicate = if app {
            Path::new(&old.to_lowercase()) == Path::new(&target.to_lowercase())
        } else {
            same_website(old, &target)
        };
        if duplicate { return Err("Already pinned. Use the card menu to edit this shortcut.".into()); }
    }
    let label = if name.trim().is_empty() { suggestion(app, &target) } else { name.trim() };
    let label = label.chars().take(120).collect();
    Ok(vec![target, label, kind.into()])
}

pub(crate) fn save_pin(ui: &mut Ui, edit: Option<usize>, app: bool, input: &str, name: &str) -> Result<usize, String> {
    let rows = ui.records.get("quick").map_or(&[][..], Vec::as_slice);
    let idx = edit.unwrap_or(rows.len());
    let new = pin(rows, edit, app, input, name)?;
    super::persist_rows(ui, "quick", |rows| {
        if let Some(i) = edit { rows[i].splice(..3, new); } else { rows.push(new); }
    })?;
    Ok(idx)
}

// Field 3 belongs to the byte count on file rows. Older rows have no rank
// and keep the existing files-first order thanks to the stable sort.
pub(crate) fn rank(records: &Records, (section, index): Key) -> usize {
    row_rank(&records[section][index])
}

fn row_rank(row: &[String]) -> usize {
    row.get(4).and_then(|s| s.parse().ok()).unwrap_or(usize::MAX)
}

fn move_cards(records: &mut Records, visible: &[Key], from: usize, to: usize) -> Result<(), String> {
    let mut all = Vec::new();
    for section in ["files", "quick"] {
        all.extend((0..records.get(section).map_or(0, Vec::len)).map(|i| (section, i)));
    }
    all.sort_by_key(|&key| rank(records, key));
    let mut moved = visible.to_vec();
    if from >= moved.len() || to >= moved.len() ||
        all.iter().filter(|key| visible.contains(key)).ne(visible.iter()) {
        return Err("Quick Access changed. Please try moving the card again.".into());
    }
    let item = moved.remove(from);
    moved.insert(to, item);
    let mut next = moved.into_iter();
    for (pos, key) in all.into_iter().enumerate() {
        let (section, i) = if visible.contains(&key) { next.next().unwrap() } else { key };
        let row = &mut records.get_mut(section).unwrap()[i];
        if row.len() < 5 { row.resize(5, String::new()); }
        row[4] = pos.to_string();
    }
    Ok(())
}

pub(crate) fn reorder(ui: &mut Ui, visible: &[Key], from: usize, to: usize) -> Result<(), String> {
    let previous = ["quick", "files"].map(|s| (s, ui.records.get(s).cloned()));
    move_cards(&mut ui.records, visible, from, to)?;
    if let Err(err) = ui.save() {
        for (s, rows) in previous {
            if let Some(rows) = rows { ui.records.insert(s.into(), rows); }
        }
        return Err(err);
    }
    backup::refresh(ui, previous[0].1.as_deref().unwrap_or_default());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_targets_and_names() {
        let link = pin(&[], None, false, " WWW.Example.org/Test?q=ABC ", "").unwrap();
        assert_eq!(link, ["https://www.example.org/Test?q=ABC", "example.org", "web"]);
        let rows = vec![link];
        assert!(pin(&rows, None, false, "HTTPS://WWW.EXAMPLE.ORG/Test?q=ABC", "Alias").is_err());
        assert_eq!(pin(&rows, Some(0), false, &rows[0][0], " Site ").unwrap()[1], "Site");
        assert!(pin(&rows, None, false, "www.example.org/test?q=ABC", "").is_ok());
        let root = pin(&[], None, false, "http://Intranet/", "").unwrap();
        assert!(pin(&[root], None, false, "http://intranet", "").is_err());
        assert!(website("[::1]:8080/page").is_ok());
        for s in ["", "https://", "file:///C:/bad", "javascript:alert(1)", "https://a:b@foo", "a b", "a:99999", "a\\b", "a..b"] {
            assert!(website(s).is_err(), "{s}");
        }
        let exe = std::env::current_exe().unwrap();
        let app = pin(&[], None, true, &format!("\"{}\"", exe.display()), "").unwrap();
        assert_eq!(app[1], exe.file_stem().unwrap().to_string_lossy());
        assert!(pin(&[app], None, true, exe.to_str().unwrap(), "").is_err());
        assert!(pin(&[], None, true, "relative.exe", "").is_err());
    }

    #[test]
    fn mixed_shelf_survives_reload_and_filtered_moves() {
        let mut records: Records = serde_json::from_str(r#"{"files":[["p","Report","copy","42"]],"quick":[["a","A","app"],["b","B","web"]]}"#).unwrap();
        let f = ("files", 0);
        let a = ("quick", 0);
        let b = ("quick", 1);
        move_cards(&mut records, &[f,a,b], 1, 0).unwrap();
        let mut restored: Records = serde_json::from_slice(&serde_json::to_vec(&records).unwrap()).unwrap();
        move_cards(&mut restored, &[a,b], 1, 0).unwrap();
        assert_eq!([b,f,a].map(|key| rank(&restored,key)), [0,1,2]);
        assert_eq!(restored["files"][0][3], "42");
        assert!(move_cards(&mut restored, &[a,b], 1, 0).is_err());
    }
}
