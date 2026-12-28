use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, atomic::AtomicBool};
use std::{fs, thread, time::{Duration, Instant}};
use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds, Management::{UserNotificationListener as Listener, UserNotificationListenerAccessStatus as Access}};
use windows::Media::Control::{GlobalSystemMediaTransportControlsSessionManager as Media, GlobalSystemMediaTransportControlsSessionPlaybackStatus as Playback};
use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};
use windows::core::HSTRING;
use crate::Ui;
mod cli;
pub(crate) mod diagnostics;
mod update;
pub(crate) use update::Schedule as UpdateSchedule;

type Outcome = Result<View, String>;
#[derive(Default, Clone, Copy, PartialEq)]
pub(crate) struct Transport {pub previous:bool,pub play:bool,pub pause:bool,pub next:bool,pub seek:bool}
#[derive(Default, Clone)]
struct View { newer:Option<bool>,installer:Option<update::Installer>,saved_update:Option<PathBuf>,rows: Vec<String>, detail: String, status: String, url: Option<String>, media_playing: Option<bool>, transport:Transport, position:i64, duration:i64, privacy: Option<String>, notifications: Option<Vec<(String,String)>> }
impl View {
    fn status(value: &str) -> Self { Self { status: value.to_owned(), ..Self::default() } }
}
#[derive(Default)]
struct Activity {
    cache: BTreeMap<String, View>,
    busy: BTreeSet<&'static str>,
    pending_media: VecDeque<(String,i64)>,
    done: VecDeque<(&'static str, Outcome)>,
    notification_ids: Option<BTreeSet<String>>,
    cleared_notifications:BTreeSet<String>,
    diagnostic_samples: Vec<String>,
    diagnostic_folder: Option<PathBuf>,
    last_capture: String,
    rewrite_cancel: Option<Arc<AtomicBool>>,
    rewrite_source: Option<String>,
    ticks: u64,
    compact: Option<(String,Instant)>,
    privacy: String,
}
fn state() -> MutexGuard<'static, Activity> {
    static DATA: OnceLock<Mutex<Activity>> = OnceLock::new();
    DATA.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}
fn job(key: &'static str, work: impl FnOnce() -> Outcome + Send + 'static) -> Result<String,String> {
    if !state().busy.insert(key) { return Ok("Already working.".into()); }
    thread::spawn(move || {
        let com = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok();
        let result = work();
        if com { unsafe { RoUninitialize() }; }
        state().done.push_back((key,result));
    });
    Ok("Working…".into())
}
fn werr(e: windows::core::Error) -> String {
    format!("Windows could not complete the request (0x{:08X}).", e.code().0 as u32)
}
fn media(command: &str, seconds: i64) -> windows::core::Result<View> {
    let manager = Media::RequestAsync()?.join()?;
    let sessions = manager.GetSessions()?;
    if sessions.Size()? == 0 { return Ok(View::status("No Windows media session is active.")); }
    let session = manager.GetCurrentSession()?;
    let request = match command {
        "play" => Some(session.TryPlayAsync()?), "pause" => Some(session.TryPauseAsync()?),
        "previous" => Some(session.TrySkipPreviousAsync()?), "next" => Some(session.TrySkipNextAsync()?),
        "seek" => Some(session.TryChangePlaybackPositionAsync(seconds * 10_000_000)?),
        _ => None,
    };
    if let Some(request) = request { if !request.join()? { return Ok(View::status("The media app declined this control.")); } }
    let item = session.TryGetMediaPropertiesAsync()?.join()?;
    let timeline = session.GetTimelineProperties()?;
    let playback=session.GetPlaybackInfo()?;let status=playback.PlaybackStatus()?;
    let playing=match status { Playback::Playing=>Some(true), Playback::Paused=>Some(false), _=>None };
    let controls=playback.Controls()?;
    let transport=Transport{previous:controls.IsPreviousEnabled()?,play:controls.IsPlayEnabled()?,pause:controls.IsPauseEnabled()?,next:controls.IsNextEnabled()?,seek:controls.IsPlaybackPositionEnabled()?};
    let rows = vec![item.Title()?.to_string(), item.Artist()?.to_string(), item.AlbumTitle()?.to_string(),
        format!("{} · {} / {} seconds", match playing {Some(true)=>"Playing",Some(false)=>"Paused",None=>"Inactive"}, timeline.Position()?.Duration / 10_000_000, timeline.EndTime()?.Duration / 10_000_000)];
    Ok(View {rows, transport, media_playing: playing, position:timeline.Position()?.Duration/10_000_000, duration:timeline.EndTime()?.Duration/10_000_000, status: session.SourceAppUserModelId()?.to_string(), ..Default::default()})
}
fn notifications(privacy: &str) -> windows::core::Result<View> {
    let listener = Listener::Current()?;
    let access = listener.GetAccessStatus()?;
    if access != Access::Allowed { return Ok(View::status(if access == Access::Denied {"Windows notification access is denied."} else {"Choose Allow access to request Windows notification access."})); }
    let items = listener.GetNotificationsAsync(NotificationKinds::Toast)?.join()?;
    let mut entries = Vec::new();
    for i in (0..items.Size()?).rev().take(100) {
        let item = items.GetAt(i)?;
        let app = item.AppInfo()?.DisplayInfo()?.DisplayName()?.to_string();
        let app_id=item.AppInfo()?.AppUserModelId()?.to_string();
        if app_id.starts_with("Microsoft.ScreenSketch_") || app_id.starts_with("Buddy.Work.Rust.") || app.eq_ignore_ascii_case("SnippingTool") {continue;}
        let id = format!("{}-{}-{}", app_id, item.Id()?, item.CreationTime()?.UniversalTime);
        let mut text = app;
        if privacy != "icon" {
            if let Ok(binding) = item.Notification()?.Visual()?.GetBinding(&KnownNotificationBindings::ToastGeneric()?) {
                let lines = binding.GetTextElements()?;
                for j in 0..lines.Size()?.min(if privacy=="full" {3} else {1}) {
                    let line: String = lines.GetAt(j)?.Text()?.to_string().chars().take(260).collect();
                    if !line.is_empty() { text.push_str(" · "); text.push_str(&line); }
                }
            }
        }
        entries.push((id,text));
    }
    Ok(View {rows: entries.iter().map(|e|e.1.clone()).collect(), privacy:Some(privacy.to_owned()), notifications: Some(entries), status: "Windows notification access is allowed.".into(), ..Default::default()})
}
fn setting(ui: &Ui, key: &str, default: &str) -> String {
    crate::core::setting(ui,key,default).to_owned()
}
fn set(ui: &mut Ui, key: &str, value: &str) -> Result<String,String> {
    let previous = ui.records.get("settings").cloned();
    crate::core::set(ui,key,value);
    if let Err(e) = ui.save() {
        match previous {Some(v) => {ui.records.insert("settings".into(), v);}, None => {ui.records.remove("settings");}}
        return Err(e);
    }
    Ok("Saved.".into())
}

pub fn actions(page: &str) -> Vec<(&'static str,&'static str)> {
    match page {
        "media" => vec![("refresh","Refresh"),("play","Play"),("pause","Pause"),("previous","Previous"),("next","Next"),("seek","Seek to seconds")],
        "notifications" => vec![("refresh","Refresh"),("allow","Allow access"),("preview","Toggle previews"),("privacy","Change privacy"),("settings","Windows settings")],
        "rewrite" => vec![("clearer","Make clearer"),("shorter","Shorten"),("professional","Professional tone"),("custom","Custom rewrite"),("cancel","Cancel"),("login","Sign in"),("status","Check sign-in"),("models","List models"),("model","Set model"),("effort","Set effort"),("default","Use saved preset"),("result","Show last result")],
        "diagnostics" => vec![("capture","Capture 15 seconds"),("open","Open reports folder"),("update","Check for update"),("download","Open release")],
        _ => Vec::new()
    }
}
pub fn render(ui: &mut Ui, page: &str) -> String {
    let data = state().cache.get(page).cloned().unwrap_or_default();
    ui.set_rows(&data.rows);
    if !data.detail.is_empty() { ui.set_detail(&data.detail); }
    if page=="rewrite" {ui.set_input(&setting(ui,"rewrite-instruction",""));}
    match page {
        "media" => {let _=media_command("refresh",0);String::new()},
        "notifications" => format!("Notification previews {}. Privacy: {}.",setting(ui,"notificationPreview","on"),setting(ui,"notificationPrivacy","title")),
        "rewrite" => format!("Enter the text below. For a custom rewrite, put the instruction in the first field. Selecting a rewrite sends that text through your signed-in Codex CLI. Model: {}. Effort: {}.",setting(ui,"rewrite-model","default"),setting(ui,"rewrite-effort","default")),
        "diagnostics" => "The local report records process memory, CPU and handles once a second.".into(),
        _ => String::new()
    }
}
pub(crate) fn open(target: &str) -> Result<String,String> {
    use windows::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    use windows::core::w;
    let result = unsafe { ShellExecuteW(None,w!("open"),&HSTRING::from(target),None,None,SW_SHOWNORMAL) };
    if result.0 as isize <= 32 {Err("Windows could not open the target.".into())} else {Ok("Opened.".into())}
}
pub(crate) fn media_command(name:&str,seconds:i64)->Result<String,String>{
    {
        let mut s=state();
        if name!="refresh" && s.busy.contains("media"){
            if name=="seek" && s.pending_media.back().is_some_and(|(last,_)|last=="seek"){
                s.pending_media.pop_back();
            }
            s.pending_media.push_back((name.into(),seconds));
            return Ok("Media control queued.".into());
        }
    }
    let command=name.to_owned();
    job("media",move || media(&command,seconds).map_err(werr))
}
pub fn action(ui: &mut Ui, page: &str, name: &str) -> Result<String,String> {
    if name == "select" { return Ok(String::new()); }
    match page {
        "media" => {
            let value = if name=="seek" { ui.input().trim().parse::<i64>().ok().filter(|n|(0..=604800).contains(n)).ok_or("Enter a time in seconds between 0 and 604800.")? } else {0};
            media_command(name,value)
        }
        "notifications" => match name {
            "settings" => open("ms-settings:notifications"),
            "preview" | "privacy" => {
                if name=="preview" {
                    let new = if setting(ui,"notificationPreview","on")=="on" {"off"} else {"on"};
                    set(ui,"notificationPreview",new)?;
                } else {
                    let mode = match setting(ui,"notificationPrivacy","title").as_str() {"title"=>"icon","icon"=>"full",_=>"title"};
                    set(ui,"notificationPrivacy",mode)?;
                }
                { let mut s=state(); s.notification_ids=None; s.cache.remove("notifications"); }
                crate::ui::refresh_notification_popup();ui.set_rows(&[]); Ok(render(ui,page))
            }
            "allow" => {
                // Windows requires the permission request to originate on the UI thread.
                let pending=Listener::Current().and_then(|l|l.RequestAccessAsync()).map_err(werr)?;
                let hide = setting(ui,"notificationPrivacy","title");
                job("notifications",move || { pending.join().map_err(werr)?;notifications(&hide).map_err(werr) })
            }
            _ => { let hide=setting(ui,"notificationPrivacy","title"); job("notifications",move ||notifications(&hide).map_err(werr)) }
        }
        "rewrite" => {
            match name {
                "result" => {
                    let text=state().cache.get("rewrite-result").map(|v|v.detail.clone()).filter(|s|!s.is_empty()).ok_or("No completed rewrite is available.")?;
                    ui.set_detail(&text);
                    return Ok("Showing the last rewrite in this session.".into());
                }
                "cancel" => {stop();return Ok("Cancellation requested.".into());}
                "model" | "effort" => {
                    let value=ui.input().trim().to_owned();
                    if !value.is_empty() && if name=="model" {!cli::model_id(&value)} else {!cli::effort(&value)} {return Err("Enter a valid value, or clear the first field to use the default.".into());}
                    return set(ui,if name=="model" {"rewrite-model"} else {"rewrite-effort"},&value);
                }
                _ => {}
            }
            if state().busy.contains("rewrite") {return Err("Another CLI request is running.".into());}
            let cancel=Arc::new(AtomicBool::new(false));
            state().rewrite_cancel=Some(cancel.clone());
            let (root, custom, text, model, effort)=(ui.profile.clone(),ui.input(),ui.detail(),setting(ui,"rewrite-model",""),setting(ui,"rewrite-effort",""));
            let cmd=if name=="default" {setting(ui,"rewrite-preset","clearer")} else {name.to_string()};
            if matches!(cmd.as_str(),"custom"|"clearer"|"shorter"|"professional") {
                if text.trim().is_empty() {return Err("Enter text to rewrite.".into());}
                if cmd=="custom" && custom.trim().is_empty(){return Err("Enter a custom instruction.".into());}
                let _=set(ui,"rewrite-preset",&cmd);
                if cmd=="custom" {let _=set(ui,"rewrite-instruction",&custom);}
                state().rewrite_source=Some(text.clone());
            }
            job("rewrite",move || cli::run(&root,&cmd,&custom,&text,&model,&effort,&cancel))
        }
        "diagnostics" => match name {
            "capture" => {
                let mut s=state();
                if s.diagnostic_folder.is_some() {return Ok("A capture is already running.".into());}
                s.diagnostic_folder=Some(ui.profile.join("diagnostics"));s.diagnostic_samples.clear();
                Ok("Capturing 15 seconds…".into())
            }
            "open" => {let dir=ui.profile.join("diagnostics");fs::create_dir_all(&dir).map_err(|e|e.to_string())?;open(&dir.to_string_lossy())}
            "update" => {
                if checking_for_update(){return Ok("Already working.".into());}
                job("diagnostics",update::check)
            }
            "download" => {
                if checking_for_update(){return Ok("Already working.".into());}
                let view=state().cache.get("diagnostics").cloned().unwrap_or_default();
                if let Some(path)=view.saved_update{crate::workspace::reveal_download(&path)?;return Ok(view.status)}
                if let Some(installer)=view.installer{return job("installer",move||update::download(installer))}
                open(&view.url.ok_or("Check for an available update first.")?)
            }
            _=>Ok(String::new())
        }
        _=>Ok(String::new())
    }
}
pub(crate) fn capture_feedback() -> (String, bool) {
    let state = state();
    if state.diagnostic_folder.is_some() {
        return (format!("Capturing… {} of 15 samples", state.diagnostic_samples.len()), true);
    }
    (state.last_capture.clone(), false)
}
pub(crate) fn checking_for_update() -> bool {
    let s=state();
    s.busy.contains("diagnostics") || s.busy.contains("installer")
}
pub(crate) fn download_caption()->&'static str{
    match state().cache.get("diagnostics"){
        Some(v) if v.saved_update.is_some()=>"Show in folder",
        Some(v) if v.installer.is_some()=>"Download installer",
        _=>"Open release",
    }
}
pub(crate) fn update_feedback() -> (String, Option<String>) {
    let s = state();
    if s.busy.contains("installer") { return ("Downloading and verifying…".into(), None); }
    if s.busy.contains("diagnostics") { return ("Checking for updates…".into(), None); }
    s.cache.get("diagnostics").map(|view| (view.status.clone(), view.url.clone())).unwrap_or_default()
}
pub(crate) fn rewrite_feedback()->String{
    let s=state();
    if s.busy.contains("rewrite"){return "Waiting for the Codex CLI…".into()}
    s.cache.get("rewrite").map(|view|view.status.clone()).unwrap_or_default()
}
pub(crate) fn rewrite_installed()->bool { cli::find().is_some() }
pub(crate) fn rewrite_busy()->bool{state().busy.contains("rewrite")}
pub fn set_rewrite_draft(ui:&mut Ui,text:&str) {
    ui.set_input(&setting(ui,"rewrite-instruction",""));
    ui.set_detail(text);ui.editor_rewrite_draft(text);
    let saved=setting(ui,"rewrite-preset","clearer");
    ui.status(&format!("Text ready. Select a rewrite action to send it. Saved preset: {saved}."));
}

pub fn stop() {
    if let Some(cancel)=&state().rewrite_cancel {cancel.store(true,std::sync::atomic::Ordering::Release);}
}

#[repr(C)]
#[derive(Default)]
struct Memory {cb:u32,faults:u32,peak_ws:usize,ws:usize,peak_paged:usize,paged:usize,peak_nonpaged:usize,nonpaged:usize,pagefile:usize,peak_pagefile:usize,private:usize}
#[link(name="psapi")]
unsafe extern "system" {fn GetProcessMemoryInfo(process:isize,mem:*mut Memory,cb:u32)->i32;}
#[link(name="kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess()->isize;
    fn GetProcessHandleCount(process:isize,n:*mut u32)->i32;
    fn GetProcessTimes(process:isize,created:*mut u64,exited:*mut u64,kernel:*mut u64,user:*mut u64)->i32;
}
fn sample() -> Result<String,String> {
    let mut mem=Memory::default();mem.cb=std::mem::size_of::<Memory>() as u32;
    let (mut c,mut e,mut k,mut u,mut handles)=(0,0,0,0,0);
    let ok=unsafe {let p=GetCurrentProcess();GetProcessMemoryInfo(p,&mut mem,mem.cb)!=0 && GetProcessTimes(p,&mut c,&mut e,&mut k,&mut u)!=0 && GetProcessHandleCount(p,&mut handles)!=0};
    if !ok {return Err("Windows process counters unavailable.".into());}
    Ok(format!("{},{},{},{},{}",stamp(),mem.private,mem.ws,(k+u)/10_000,handles))
}
fn stamp() -> u128 {std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis()}
fn report(folder:&Path,samples:&[String])->Result<String,String> {
    use std::io::Write;
    fs::create_dir_all(folder).map_err(|e|e.to_string())?;
    let path=folder.join(format!("performance-{}.csv",stamp()));
    let pending=path.with_extension("csv.tmp");
    let mut file=fs::OpenOptions::new().write(true).create_new(true).open(&pending).map_err(|e|e.to_string())?;
    let write=writeln!(file,"unix_ms,private_bytes,working_set_bytes,cpu_total_ms,handles")
        .and_then(|()|writeln!(file,"{}",samples.join("\r\n"))).and_then(|()|file.flush());
    drop(file);
    if let Err(error)=write.and_then(|()|fs::rename(&pending,&path)){
        let _=fs::remove_file(&pending);
        return Err(error.to_string());
    }
    Ok("Saved 15 samples to the local diagnostics folder.".into())
}
pub fn tick(ui: &mut Ui) {
    update::poll(ui);
    let (poll,mut completed,capturing)={
        let mut s=state();
        let privacy=setting(ui,"notificationPrivacy","title");
        if s.privacy!=privacy {
            s.privacy=privacy;s.cache.remove("notifications");s.compact=None;
            if ui.page=="notifications"{ui.set_rows(&[]);}
        }
        if setting(ui,"notificationPreview","on")!="on"{s.compact=None;}
        s.ticks=s.ticks.wrapping_add(1);
        let capturing = s.diagnostic_folder.is_some();
        if let Some(folder)=s.diagnostic_folder.clone() {
            match sample() {
                Ok(line)=>{s.diagnostic_samples.push(line);
                    if s.diagnostic_samples.len()==15 {
                        let outcome=report(&folder,&s.diagnostic_samples).map(|msg|View::status(&msg));
                        s.done.push_back(("capture",outcome));s.diagnostic_folder=None;
                    }
                }
                Err(e)=>{s.done.push_back(("capture",Err(e)));s.diagnostic_folder=None;}
            }
        }
        (s.ticks%5==2,std::mem::take(&mut s.done),capturing)
    };
    if poll && !ui.isolated {
        if matches!(ui.page,"media"|"home") && !state().busy.contains("media") {let _=job("media",|| media("refresh",0).map_err(werr));}
        if (ui.page=="notifications" || crate::ui::notification_popup_open() || setting(ui,"notificationPreview","on")=="on") && !state().busy.contains("notifications") {
            let hide=setting(ui,"notificationPrivacy","title");
            let _=job("notifications",move ||notifications(&hide).map_err(werr));
        }
    }
    while let Some((key,result))=completed.pop_front() {
        let pending_media = {
            let mut s = state();
            s.busy.remove(key);
            if key == "media" { s.pending_media.pop_front() } else { None }
        };
        if let Some((command,seconds)) = pending_media {
            // Finish queued user controls before presenting the final playback state.
            let _ = media_command(&command, seconds);
            continue;
        }
        let success=result.is_ok();
        let mut view=result.unwrap_or_else(|e|View::status(&e));
        if key=="diagnostics" { update::checked(ui,view.newer); }
        let key=if key=="installer"{"diagnostics"}else{key};
        // Keep the last usable action on transient failures and keep a
        // verified download when a new check finds the same release.
        if key=="diagnostics" {
            if let Some(old)=state().cache.get(key) {
                if view.newer.is_none() && view.saved_update.is_none() && (old.newer==Some(true) || old.saved_update.is_some()) {
                    view=View{status:view.status,..old.clone()};
                } else if view.newer==Some(true) && view.url==old.url && old.saved_update.as_ref().is_some_and(|p|p.is_file()) {
                    view.saved_update=old.saved_update.clone();
                }
            }
        }
        let mut toast=None;
        let mut source_text=None;
        let home_media=key=="media" && matches!(ui.page,"home"|"media") && ui.expanded;
        let previous_media=if home_media{media_details()}else{None};
        let mut view_changed=true;
        {
            let mut s=state();
            if key=="rewrite" {
                s.rewrite_cancel=None;
                source_text=s.rewrite_source.take();
                if !view.detail.is_empty() {s.cache.insert("rewrite-result".into(),view.clone());}
            }
            if key=="notifications" {
                if view.privacy.as_ref().is_some_and(|mode|*mode!=s.privacy) {continue;}
                if let Some(entries)=view.notifications.take() {
                    if let Some(prev)=s.notification_ids.as_ref() {
                        let mut fresh=entries.iter().filter(|(id,_)|!prev.contains(id));
                        if let Some((_,first))=fresh.next(){
                            let app=first.split(" · ").next().unwrap_or("");
                            let more=fresh.filter(|(_,t)|t.split(" · ").next()==Some(app)).count();
                            toast=Some(if more>0 && setting(ui,"notificationGrouping","on")=="on" {format!("{app} · {} notifications",more+1)} else {first.clone()});
                        }
                    }
                    let current=entries.iter().map(|(id,_)|id.clone()).collect::<BTreeSet<_>>();
                    s.cleared_notifications.retain(|id|current.contains(id));
                    let visible:Vec<_>=entries.into_iter().filter(|(id,_)|!s.cleared_notifications.contains(id)).collect();
                    view.rows=visible.iter().map(|(_,text)|text.clone()).collect();
                    view.notifications=Some(visible);
                    s.notification_ids=Some(current);
                } else {s.notification_ids=None;}
            }
            if key=="notifications" {
                view_changed=s.cache.get(key).is_none_or(|old|old.notifications!=view.notifications || old.status!=view.status);
            }
            if key=="capture" {s.last_capture=view.status.clone();} else {s.cache.insert(key.into(),view.clone());}
        }
        if let Some(t)=toast {if setting(ui,"notificationPreview","on")=="on" {
            let seconds=setting(ui,"notificationDuration","12").parse::<u64>().unwrap_or(12).clamp(10,30);
            state().compact=Some((t.clone(),Instant::now()+Duration::from_secs(seconds)));
            ui.status(&t);
        }}
        if ui.page=="settings" && matches!(key,"capture"|"diagnostics"|"rewrite"|"notifications"){ui.status(&view.status);if view_changed{ui.layout();}}
        if ui.page=="notifications" && key=="notifications" && view_changed{ui.layout();}
        if home_media {
            let current=media_details();
            if current.is_some()!=previous_media.is_some(){ui.layout();}
            else if current!=previous_media || (ui.page=="media" && current.is_none()){ui.refresh_home_media();}
        }
        if ui.page==key || (ui.page=="diagnostics" && key=="capture") {
            if (success || key=="notifications") && key!="capture" && view_changed {
                ui.set_rows(&view.rows);
                if !view.detail.is_empty() {
                    if source_text.as_ref().is_some_and(|initial| *initial!=ui.detail()){
                        view.status="Rewrite ready. Choose Show last result to keep or replace the current draft.".into();
                    } else {ui.set_detail(&view.detail);if key=="rewrite"&&source_text.is_some(){ui.editor_rewrite_result(&view.detail);}}
                }
            }
            ui.status(&view.status);
            if key=="rewrite" && ui.page=="rewrite" && ui.expanded && !view.rows.is_empty(){
                if let Some(model)=ui.choose_rewrite_model(&view.rows){
                    match set(ui,"rewrite-model",&model){Ok(_)=>ui.status(&format!("Using {model}.")),Err(e)=>ui.error(&e)}
                }
            }
            if key=="capture" {ui.reload_diagnostic_report();}
            if key=="rewrite" || ui.page=="diagnostics" {ui.layout();}
        }
    }
    if capturing && matches!(ui.page, "settings" | "diagnostics") && ui.expanded { ui.layout(); }
    crate::ui::refresh_notification_popup();
}

pub(crate) fn notification_permission()->&'static str{
    let s=state();let Some(v)=s.cache.get("notifications")else{return "unspecified"};
    if v.status.contains("is allowed"){"allowed"}else if v.status.contains("is denied"){"denied"}else{"unspecified"}
}
pub(crate) fn clear_notice_history(ids:&[String]){
    let mut s=state();
    s.cleared_notifications.extend(ids.iter().cloned());
    if let Some(view)=s.cache.get_mut("notifications"){
        if let Some(entries)=&mut view.notifications{
            entries.retain(|(id,_)|!ids.contains(id));
            view.rows=entries.iter().map(|(_,text)|text.clone()).collect();
        }
    }
}
pub(crate) fn notice_entries()->Vec<(String,String)>{
    state().cache.get("notifications").and_then(|v|v.notifications.clone()).unwrap_or_default()
}
pub(crate) fn has_media_session()->bool{state().cache.get("media").is_some_and(|v|v.media_playing.is_some())}
pub(crate) fn notice_titles()->Vec<String>{state().cache.get("notifications").map(|v|v.rows.clone()).unwrap_or_default()}
pub(crate) fn media_availability()->String{
    state().cache.get("media").map(|v|v.status.clone()).filter(|s|!s.is_empty() && s!="No Windows media session is active.")
        .unwrap_or_else(||"Play audio or video in a Windows media app.".into())
}
pub(crate) fn media_details()->Option<(String,String,i64,i64,bool,Transport)>{
    let s=state();let v=s.cache.get("media")?;let playing=v.media_playing?;
    let artist=[v.rows.get(1).map(String::as_str).unwrap_or(""),v.status.as_str()].into_iter().filter(|s|!s.is_empty()).collect::<Vec<_>>().join(" · ");
    Some((v.rows.first()?.clone(),artist,v.position,v.duration,playing,v.transport))
}
pub(crate) fn home_media()->Option<String> {
    let s=state();
    let view=s.cache.get("media")?;
    if view.media_playing!=Some(true) {return None;}
    let label=view.rows.iter().take(2).filter(|v|!v.is_empty()).map(String::as_str).collect::<Vec<_>>().join(" · ");
    (!label.is_empty()).then_some(label)
}

pub fn compact_preview()->Option<String> {
    let mut s=state();
    if s.compact.as_ref().is_some_and(|(_,until)|Instant::now()>=*until) {s.compact=None;}
    s.compact.as_ref().map(|(text,_)|text.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore="opens native media controls on a private desktop without sending commands to a media player"]
    fn home_media_buttons_follow_session_capabilities(){
        use windows_sys::Win32::UI::{Input::KeyboardAndMouse::IsWindowEnabled,WindowsAndMessaging::*};
        crate::workspace::with_private_test_desktop(||unsafe{
            let h=CreateWindowExW(0,crate::ui::wide("STATIC").as_ptr(),std::ptr::null(),WS_POPUP,0,0,840,300,std::ptr::null_mut(),std::ptr::null_mut(),std::ptr::null_mut(),std::ptr::null());
            let mut ui=Ui::new(windows::Win32::Foundation::HWND(h),std::env::temp_dir().join(format!("Buddy-media-{}",std::process::id())),true).unwrap();ui.expanded=true;
            let mut session=View{rows:vec!["Test radio".into(),"Test artist".into()],duration:180,position:12,media_playing:Some(true),..Default::default()};
            for (capabilities,expected) in [(Transport{pause:true,..Default::default()},[false,true,false,false]),(Transport{previous:true,pause:false,next:true,seek:true,..Default::default()},[true,false,true,true])]{
                session.transport=capabilities;state().cache.insert("media".into(),session.clone());ui.navigate("home");
                for (i,enabled) in expected.into_iter().enumerate(){let control=GetDlgItem(h,3520+i as i32);assert!(!control.is_null());assert_eq!(IsWindowEnabled(control)!=0,enabled);}
            }
            // A repeated background poll must leave a thumb being dragged
            // alone. A new playback position should still reach the control.
            use windows_sys::Win32::UI::{Controls::{TB_ENDTRACK,TB_THUMBTRACK,TBM_GETNUMTICS,TBM_GETRANGEMAX,TBM_SETPOS},Input::KeyboardAndMouse::{VK_END,VK_LEFT}};
            const TBM_GETPOS:u32=WM_USER;
            let seek=GetDlgItem(h,3523);
            assert_eq!(SendMessageW(seek,TBM_GETRANGEMAX,0,0),36);
            assert!(SendMessageW(seek,TBM_GETNUMTICS,0,0)<=11);
            SendMessageW(seek,TBM_SETPOS,1,8); // 40 seconds
            state().done.push_back(("media",Ok(session.clone())));tick(&mut ui);
            assert_eq!(SendMessageW(seek,TBM_GETPOS,0,0),8);
            session.position=13;
            state().done.push_back(("media",Ok(session.clone())));tick(&mut ui);
            assert_eq!(SendMessageW(seek,TBM_GETPOS,0,0),3); // nearest stop to 13s is 15s
            SendMessageW(seek,TBM_SETPOS,1,9);
            ui.home_seek_scroll(seek,TB_THUMBTRACK as _);
            session.position=16;
            state().done.push_back(("media",Ok(session.clone())));tick(&mut ui);
            assert_eq!(SendMessageW(seek,TBM_GETPOS,0,0),9);
            assert_eq!(crate::ui::window_text(seek,64),"Media position, 0:45");
            // Keep commands local while exercising the same release path as the real window.
            state().busy.insert("media");
            ui.home_seek_scroll(seek,TB_ENDTRACK as _);
            assert_eq!(state().pending_media.back(),Some(&("seek".into(),45)));
            SendMessageW(seek,TBM_SETPOS,1,10);
            ui.home_seek_scroll(seek,TB_ENDTRACK as _);
            assert_eq!(state().pending_media.pop_front(),Some(("seek".into(),50)));
            state().busy.remove("media");
            for (duration,last) in [(183,37),(7,7),(604800,120960)]{
                session.duration=duration;
                state().done.push_back(("media",Ok(session.clone())));tick(&mut ui);
                assert_eq!(SendMessageW(seek,TBM_GETRANGEMAX,0,0),last);
                assert!(SendMessageW(seek,TBM_GETNUMTICS,0,0)<=11);
                SendMessageW(seek,WM_KEYDOWN,VK_END as _,0);
                assert_eq!(SendMessageW(seek,TBM_GETPOS,0,0),last);
                SendMessageW(seek,WM_KEYDOWN,VK_LEFT as _,0);
                assert_eq!(SendMessageW(seek,TBM_GETPOS,0,0),last-1);
            }
            session.media_playing=Some(false);session.transport.play=true;
            state().done.push_back(("media",Ok(session.clone())));tick(&mut ui);
            let play=GetDlgItem(h,3521);
            assert_ne!(GetWindowLongW(play,GWL_STYLE) as u32 & WS_VISIBLE,0);
            assert_eq!(crate::ui::window_text(play,64),"Play");
            assert_ne!(IsWindowEnabled(play),0);
            state().busy.insert("media");
            ui.command(3521,BN_CLICKED as u16);
            assert_eq!(state().pending_media.pop_front(),Some(("play".into(),0)));
            state().busy.remove("media");
            session.transport.play=false;
            state().done.push_back(("media",Ok(session)));tick(&mut ui);
            assert_eq!(IsWindowEnabled(play),0);
            state().done.push_back(("media",Ok(View::default())));tick(&mut ui);
            assert_eq!(GetWindowLongW(seek,GWL_STYLE) as u32 & WS_VISIBLE,0);
            state().busy.insert("media"); // Keep the automatic refresh inside this fixture.
            ui.navigate("media");
            let refresh=GetDlgItem(h,3524);
            assert_ne!(refresh,seek);
            assert_eq!(crate::ui::window_text(refresh,64),"Refresh media");
            assert_eq!(crate::ui::window_text(GetDlgItem(h,3525),64),"No active playback");
            assert_ne!(GetWindowLongW(refresh,GWL_STYLE) as u32 & WS_VISIBLE,0);
            assert_eq!(GetWindowLongW(GetDlgItem(h,300),GWL_STYLE) as u32 & WS_VISIBLE,0);
            state().busy.remove("media");state().cache.remove("media");drop(ui);DestroyWindow(h);
        });
    }
    #[test]
    #[ignore="uses a private notification popup with synthetic Windows notification IDs"]
    fn notification_popup_updates_and_clears_only_painted_items(){
        use windows_sys::Win32::{Foundation::RECT,UI::WindowsAndMessaging::*};
        let feed=|names:&[&str]|crate::with_ui(|ui|{
            let entries=names.iter().map(|n|(n.to_string(),format!("App · {n}"))).collect();
            state().done.push_back(("notifications",Ok(View{privacy:Some("title".into()),notifications:Some(entries),..Default::default()})));
            tick(ui);
        });
        crate::island_capture_test::with_workflow_window(|_,hwnd|unsafe{
            feed(&["A"]);
            SendMessageW(GetDlgItem(hwnd,180),BM_CLICK,0,0);
            let popup=FindWindowW(crate::ui::wide("BuddyRustNotificationCenter").as_ptr(),std::ptr::null());
            assert!(!popup.is_null());let mut before=RECT::default();GetClientRect(popup,&mut before);
            feed(&["D","C","B","A"]);
            let mut rect=RECT::default();GetClientRect(popup,&mut rect);
            assert!(rect.bottom>before.bottom);
            // The private desktop has no compositor scheduling native paints.
            SendMessageW(popup,WM_PAINT,0,0);
            // A newer item has arrived since the last paint, at the same window size.
            feed(&["E","D","C","B","A"]);
            SendMessageW(popup,WM_KEYDOWN,13,0);
            feed(&["E","D","C","B","A"]);
            assert_eq!(notice_titles(),["App · E"]);
            DestroyWindow(popup);
        });
    }
    #[test]
    fn counters_have_five_numeric_fields() {
        let result=sample().unwrap();
        let fields:Vec<u128>=result.split(',').map(|v| v.parse().expect("numeric performance counter")).collect();
        assert_eq!(fields.len(),5);
        assert!(fields[1]>0 && fields[2]>0 && fields[4]>0);
    }
}
