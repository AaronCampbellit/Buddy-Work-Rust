//! Preview only CSV files written by Buddy's performance capture.
use std::{fs, io::{self, Read}, path::{Path, PathBuf}};

pub(crate) struct Report {
    pub name: String,
    pub summary: String,
}

pub(crate) fn latest(folder: &Path) -> io::Result<Option<Report>> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let mut newest: Option<(u128, PathBuf)> = None;
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        let Some(timestamp) = name.to_str().and_then(|n| n.strip_prefix("performance-"))
            .and_then(|n| n.strip_suffix(".csv")).and_then(|n| n.parse::<u128>().ok()) else { continue };
        if newest.as_ref().is_none_or(|(old, _)| timestamp > *old) && entry.file_type()?.is_file() {
            newest = Some((timestamp, entry.path()));
        }
    }
    let Some((_, path)) = newest else { return Ok(None) };
    let mut csv = String::new();
    fs::File::open(&path)?.take(8192).read_to_string(&mut csv)?;
    let summary = preview(&csv).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Unrecognized performance report format"))?;
    Ok(Some(Report { name: path.file_name().unwrap().to_string_lossy().into_owned(), summary }))
}

fn preview(csv: &str) -> Option<String> {
    let mut lines = csv.lines();
    if lines.next()? != "unix_ms,private_bytes,working_set_bytes,cpu_total_ms,handles" { return None; }
    let mut samples = 0;
    let mut first_cpu = 0;
    let mut last = [0u64; 5];
    for line in lines {
        let mut fields = line.split(',');
        for value in &mut last { *value = fields.next()?.parse().ok()?; }
        if fields.next().is_some() { return None; }
        if samples == 0 { first_cpu = last[3]; }
        samples += 1;
    }
    (samples > 0).then(|| format!(
        "{samples} samples  ·  {:.1} MiB private  ·  {:.1} MiB working set\r\n{} ms process CPU during capture  ·  {} handles at last sample",
        last[1] as f64 / 1048576.0, last[2] as f64 / 1048576.0, last[3].saturating_sub(first_cpu), last[4]
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_reports_cpu_difference_and_last_memory_sample() {
        let header = "unix_ms,private_bytes,working_set_bytes,cpu_total_ms,handles\r\n";
        let csv = format!("{header}1000,0,0,47,30\r\n2000,1572864,3145728,60,44\r\n");
        let summary = preview(&csv).unwrap();
        assert!(summary.contains("2 samples") && summary.contains("1.5 MiB private") && summary.contains("13 ms process CPU") && summary.contains("44 handles"));
        assert!(preview(header).is_none());
        assert!(preview(&format!("{csv}3000,1,2")).is_none());
    }
}
