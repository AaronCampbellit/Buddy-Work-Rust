use super::{Outcome,View};
use std::ffi::c_void;
use windows::{Foundation::Uri, core::HSTRING};

type H = *mut c_void;
#[link(name="winhttp")]
unsafe extern "system" {
    fn WinHttpOpen(agent:*const u16,access:u32,proxy:*const u16,bypass:*const u16,flags:u32)->H;
    fn WinHttpConnect(session:H,host:*const u16,port:u16,reserved:u32)->H;
    fn WinHttpOpenRequest(connection:H,verb:*const u16,target:*const u16,version:*const u16,referer:*const u16,accept:*const *const u16,flags:u32)->H;
    fn WinHttpSetTimeouts(session:H,resolve:i32,connect:i32,send:i32,receive:i32)->i32;
    fn WinHttpSetOption(request:H,option:u32,data:*mut c_void,size:u32)->i32;
    fn WinHttpSendRequest(request:H,headers:*const u16,hlen:u32,data:*const c_void,len:u32,total:u32,context:usize)->i32;
    fn WinHttpReceiveResponse(request:H,reserved:*mut c_void)->i32;
    fn WinHttpQueryHeaders(request:H,level:u32,name:*const u16,buffer:*mut c_void,size:*mut u32,index:*mut u32)->i32;
    fn WinHttpReadData(request:H,buffer:*mut c_void,size:u32,read:*mut u32)->i32;
    fn WinHttpCloseHandle(h:H)->i32;
}
struct Handle(H);
impl Handle {fn new(h:H)->Result<Self,String>{if h.is_null(){Err("Windows HTTPS connection failed.".into())}else{Ok(Self(h))}}}
impl Drop for Handle {fn drop(&mut self){unsafe{WinHttpCloseHandle(self.0);}}}
fn wide(s:&str)->Vec<u16>{s.encode_utf16().chain(Some(0)).collect()}
fn url(text:&str)->Result<Uri,String>{
    if text.len()>4096 || text.chars().any(|c|c.is_control() || c=='\\') {return Err("Invalid update URL.".into());}
    let uri=Uri::CreateUri(&HSTRING::from(text)).map_err(|_|"Invalid update URL.")?;
    if uri.SchemeName().map_err(|_|"Invalid scheme.")?.to_string()!="https" || uri.Host().map_err(|_|"Invalid host.")?.is_empty() ||
       !uri.UserName().map_err(|_|"Invalid URL.")?.is_empty() || !uri.Password().map_err(|_|"Invalid URL.")?.is_empty(){return Err("A credential-free HTTPS URL is required.".into());}
    Ok(uri)
}
fn get(uri:&Uri, limit:usize, installer:bool)->Result<Vec<u8>,String>{
    use std::ptr::{null,null_mut};
    let host=wide(&uri.Host().map_err(|_|"Invalid host.")?.to_string());
    let target=wide(&format!("{}{}",uri.Path().map_err(|_|"Invalid path.")?,uri.Query().map_err(|_|"Invalid query.")?));
    let port=u16::try_from(uri.Port().map_err(|_|"Invalid port.")?).map_err(|_|"Invalid port.")?;
    unsafe {
        let session=Handle::new(WinHttpOpen(wide(concat!("Buddy-Work-Rust/",env!("CARGO_PKG_VERSION"))).as_ptr(),4,null(),null(),0))?;
        if WinHttpSetTimeouts(session.0,10000,10000,10000,10000)==0 {return Err("Unable to set HTTPS timeouts.".into());}
        let conn=Handle::new(WinHttpConnect(session.0,host.as_ptr(),port,0))?;
        let req=Handle::new(WinHttpOpenRequest(conn.0,wide("GET").as_ptr(),target.as_ptr(),null(),null(),null(),0x00800000))?;
        // GitHub redirects installers to its asset CDN. Keep WinHTTP's default
        // HTTPS downgrade protection. Manifests never follow redirects.
        let mut disable=1u32|4|if installer{0}else{2};
        if WinHttpSetOption(req.0,63,(&mut disable as *mut u32).cast(),4)==0 || WinHttpSendRequest(req.0,null(),0,null(),0,0,0)==0 || WinHttpReceiveResponse(req.0,null_mut())==0 {return Err("The update channel is unavailable.".into());}
        let mut status=0u32;let mut bytes=4u32;
        if WinHttpQueryHeaders(req.0,19|0x2000_0000,null(),(&mut status as *mut u32).cast(),&mut bytes,null_mut())==0 {return Err("Unable to read the update channel status.".into());}
        if status!=200 {return Err(format!("The update channel returned HTTP {status}. Try again later."));}
        let mut data=Vec::new();let mut buffer=[0u8;8192];
        loop {
            bytes=0;
            if WinHttpReadData(req.0,buffer.as_mut_ptr().cast(),buffer.len() as u32,&mut bytes)==0{return Err("Unable to read the update response.".into());}
            if bytes==0 {return Ok(data);}
            if data.len()+bytes as usize>limit{return Err("The update response exceeds the size limit.".into());}
            data.extend_from_slice(&buffer[..bytes as usize]);
        }
    }
}
fn order(version:&str)->Option<(u32,u32,u32,bool,u32)>{
    let (main,beta)=match version.split_once("-beta.") {Some((m,b))=>(m,Some(b.parse().ok()?)),None=>(version,None)};
    let mut v=main.split('.');
    let out=(v.next()?.parse().ok()?,v.next()?.parse().ok()?,v.next()?.parse().ok()?,beta.is_none(),beta.unwrap_or(0));
    v.next().is_none().then_some(out)
}
const REPO: &str = "AaronCampbellit/Buddy-Work-Rust";
const PAGE_SIZE: usize = 100;
const INSTALLERS: [&str; 2] = ["Buddy-Setup-x64.exe", "Buddy-Work-Rust-Setup-x64.exe"];

#[derive(serde::Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    #[serde(default)]
    created_at:String,
    assets: Vec<Asset>,
}

#[derive(serde::Deserialize)]
struct Asset {
    name: String,
    state: String,
    digest:Option<String>,
    size:Option<usize>,
}

impl Release{
    fn installer(&self)->Option<&Asset>{
        INSTALLERS.iter().find_map(|&name|self.assets.iter().find(|a|a.name==name && a.state=="uploaded"))
    }
    fn preview(&self)->bool{
        self.tag_name.starts_with("preview-") && self.tag_name.len()>8 &&
        self.tag_name.bytes().all(|b|b.is_ascii_alphanumeric() || b"-_.".contains(&b)) &&
        self.created_at.len()==20 && self.created_at.ends_with('Z') && self.installer().is_some()
    }
}
fn build_date()->String{
    use windows_sys::Win32::{Foundation::{FILETIME,SYSTEMTIME},System::Time::FileTimeToSystemTime};
    let ticks=(env!("BUDDY_BUILD_SECONDS").parse::<u64>().unwrap()+11644473600)*10000000;
    let file=FILETIME{dwLowDateTime:ticks as _,dwHighDateTime:(ticks>>32) as _};
    let mut t=SYSTEMTIME::default();
    unsafe{FileTimeToSystemTime(&file,&mut t);}
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",t.wYear,t.wMonth,t.wDay,t.wHour,t.wMinute,t.wSecond)
}
struct Releases{versioned:Release,preview:Option<Release>}
fn latest_github_release(mut fetch_page: impl FnMut(usize) -> Result<Vec<u8>, String>) -> Result<Releases, String> {
    let mut newest = None;
    let mut preview:Option<Release>=None;
    for page in 1.. {
        let releases: Vec<Release> = serde_json::from_slice(&fetch_page(page)?)
            .map_err(|_| "GitHub returned an invalid release list.")?;
        let last_page = releases.len() < PAGE_SIZE;
        for release in releases {
            if release.draft { continue; }
            if release.preview() && preview.as_ref().is_none_or(|p|p.created_at<release.created_at){
                preview=Some(release);
                continue
            }
            let version = release.tag_name.strip_prefix('v').unwrap_or(&release.tag_name);
            let Some(rank) = order(version) else { continue };
            if newest.as_ref().is_none_or(|(best, _)| rank > *best) {
                newest = Some((rank, release));
            }
        }
        if last_page { break; }
    }
    newest.map(|(_, versioned)| Releases{versioned,preview}).ok_or_else(|| "No published Buddy releases with a supported version were found on GitHub.".into())
}

fn compare(version: &str, download: String, current: &str) -> Outcome {
    let latest = order(version).ok_or("Invalid release version.")?;
    let installed = order(current).ok_or("Invalid build version.")?;
    if latest > installed {
        Ok(View { url: Some(download), status: format!("Buddy {version} is available."), ..Default::default() })
    } else {
        Ok(View::status(&format!("Buddy {current} is up to date.")))
    }
}

#[derive(Clone)]
pub(super) struct Installer {url:String,sha256:String,size:Option<usize>}

fn github_update(releases:Releases,current:&str,built:&str)->Outcome{
    let tag=releases.versioned.tag_name.trim_start_matches('v');
    // Preview tags do not have an ordered version. Only offer them to a
    // matching beta and only when their source postdates the installed build.
    let preview=releases.preview.filter(|p|current.contains("-beta.") && tag==current &&
        p.created_at.as_str()>built && p.created_at>releases.versioned.created_at);
    let release=preview.unwrap_or(releases.versioned);
    let tag=&release.tag_name;
    let asset=release.installer();
    let link=match asset{
        Some(a)=>format!("https://github.com/{REPO}/releases/download/{tag}/{}",a.name),
        None=>format!("https://github.com/{REPO}/releases/tag/{tag}"),
    };
    let mut view=if release.preview(){
        View{url:Some(link),status:format!("Buddy preview {tag} is available."),..Default::default()}
    }else{compare(tag.trim_start_matches('v'),link,current)?};
    if let (Some(url),Some(asset))=(&view.url,asset){
        if let (Some(digest),Some(size))=(&asset.digest,asset.size){
            let sha256=digest.strip_prefix("sha256:").filter(|s|s.len()==64 && s.bytes().all(|b|b.is_ascii_hexdigit()))
                .ok_or("Invalid GitHub installer checksum.")?;
            view.installer=Some(Installer{url:url.clone(),sha256:sha256.to_ascii_lowercase(),size:Some(size)});
        }
    }
    Ok(view)
}

fn verified(install:&Installer,bytes:&[u8])->bool{
    use sha2::{Digest,Sha256};
    !bytes.is_empty() && install.size.is_none_or(|n|bytes.len()==n) && format!("{:x}",Sha256::digest(bytes))==install.sha256
}
fn fetch_installer(install:&Installer)->Result<Vec<u8>,String>{
    let limit=install.size.unwrap_or(128*1024*1024);
    if !(1..=128*1024*1024).contains(&limit){return Err("Invalid installer size.".into())}
    let bytes=get(&url(&install.url)?,limit,true)?;
    if !verified(install,&bytes){return Err("Installer verification failed. Nothing was saved.".into())}
    Ok(bytes)
}
pub(super) fn download(install:Installer)->Outcome{
    use std::io::Write;
    let folder=crate::workspace::downloads_dir().ok_or("Cannot find your Downloads folder.")?;
    let bytes=fetch_installer(&install)?;
    let name=format!("Buddy-Setup-x64-{}.exe",crate::core::now());
    let path=folder.join(&name);
    let mut file=std::fs::File::create_new(&path).map_err(|_|"Cannot create a file in Downloads.")?;
    // Mark it as an Internet download before writing any executable content.
    let mut zone=path.as_os_str().to_owned();zone.push(":Zone.Identifier");
    let saved=std::fs::write(zone,b"[ZoneTransfer]\r\nZoneId=3\r\n").and_then(|_|file.write_all(&bytes)).and_then(|_|file.sync_all());
    drop(file);
    if saved.is_err(){let _=std::fs::remove_file(path);return Err("Could not save the verified installer in Downloads.".into())}
    Ok(View{status:format!("Verified and saved {name} in Downloads."),saved_update:Some(path),url:Some(install.url),..Default::default()})
}

fn manifest_update(data: &[u8], current: &str) -> Outcome {
    let manifest: serde_json::Value = serde_json::from_slice(data).map_err(|_| "Invalid update manifest.")?;
    let version = manifest["version"].as_str().ok_or("Missing release version.")?;
    let release = manifest["url"].as_str().ok_or("Missing release URL.")?;
    url(release)?;
    compare(version, release.into(), current)
}

pub(super) fn check() -> Outcome {
    let current = env!("CARGO_PKG_VERSION");
    if let Some(endpoint) = std::env::var_os("BUDDY_UPDATE_MANIFEST_URL") {
        let data = get(&url(&endpoint.to_string_lossy())?, 64 * 1024,false)?;
        return manifest_update(&data, current);
    }
    // Shared networks can exhaust the anonymous GitHub API quota.
    use std::{sync::Mutex,time::{Duration,Instant}};
    static RECENT:Mutex<Option<(Instant,View)>>=Mutex::new(None);
    if let Some((at,last))=&*RECENT.lock().unwrap(){
        if at.elapsed()<Duration::from_secs(60){return Ok(last.clone())}
    }
    let result=github_check(current,&build_date())?;
    *RECENT.lock().unwrap()=Some((Instant::now(),result.clone()));
    Ok(result)
}
fn github_check(current:&str,built:&str)->Outcome{
    let release = latest_github_release(|page| {
        let endpoint = format!("https://api.github.com/repos/{REPO}/releases?per_page={PAGE_SIZE}&page={page}");
        get(&url(&endpoint)?, 8 * 1024 * 1024,false)
    });
    resolve_release(release,current,built)
}

fn resolve_release(release:Result<Releases,String>,current:&str,built:&str)->Outcome{
    match release{
        Ok(releases)=>github_update(releases,current,built),
        Err(api)=>feed_check(current,|endpoint,asset|{
            get(&url(endpoint)?,if asset{64*1024}else{2*1024*1024},asset)
        }).or_else(|feed|Ok(View{
            status:format!("Could not check GitHub. API failed. {api} Release feed failed. {feed} Choose Open release to check manually."),
            url:Some(format!("https://github.com/{REPO}/releases")),..Default::default()
        })),
    }
}

// The public Atom feed is served independently of the REST API. Only use
// version tags from this repository's entry links, never links in release notes.
fn feed_check(current:&str,mut fetch:impl FnMut(&str,bool)->Result<Vec<u8>,String>)->Outcome{
    let base=format!("https://github.com/{REPO}/releases");
    let feed=fetch(&format!("{base}.atom"),false)?;
    let xml=std::str::from_utf8(&feed).map_err(|_|"Invalid release feed.")?;
    let prefix=format!("href=\"{base}/tag/");
    let (_,tag,version)=xml.split("<entry>").skip(1).filter_map(|entry|{
        let header=entry.split_once("</entry>")?.0.split("<content").next()?;
        let link=header.split("<link ").skip(1).find_map(|s|s.split_once('>')?.0.split_once(&prefix).map(|p|p.1))?;
        let tag=link.split_once('"')?.0;
        let version=tag.strip_prefix('v').unwrap_or(tag);
        if !version.bytes().all(|b|b.is_ascii_digit() || b".-beta".contains(&b)){return None}
        Some((order(version)?,tag,version))
    }).max_by_key(|v|v.0).ok_or("No versioned releases in GitHub feed.")?;
    let mut view=compare(version,format!("{base}/tag/{tag}"),current)?;
    if view.url.is_some(){
        // The feed has no asset metadata. Offer a direct download only with
        // the publisher's checksum for this exact release and installer.
        let assets=format!("{base}/download/{tag}");
        let sums=fetch(&format!("{assets}/checksums.sha256"),true).unwrap_or_default();
        let name=INSTALLERS[0];
        let hash=std::str::from_utf8(&sums).unwrap_or_default().lines().find_map(|line|{
            let mut fields=line.split_whitespace();
            let digest=fields.next()?;
            (fields.next()==Some(name) && fields.next().is_none() && digest.len()==64 &&
                digest.bytes().all(|b|b.is_ascii_hexdigit())).then(||digest.to_ascii_lowercase())
        });
        if let Some(sha256)=hash{
            view.installer=Some(Installer{url:format!("{assets}/{name}"),sha256,size:None});
        }
    }
    Ok(view)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn github(tag: &str, draft: bool, names: &[&str]) -> Value {
        let assets = names.iter().map(|name| json!({"name": name, "state": "uploaded"})).collect::<Vec<_>>();
        json!({"tag_name": tag, "draft": draft, "assets": assets})
    }

    #[test]
    fn feed_only_uses_repo_versions_and_the_matching_installer_digest(){
        let entry=|repo:&str,v:&str|format!(r#"<entry><link href="https://github.com/{repo}/releases/tag/v{v}"/><content>text</content></entry>"#);
        let feed=entry(REPO,"2.1.0-beta.9")+&entry("someone/else","7.0.0")+&entry(REPO,"2.1.0-beta.10")+&entry(REPO,"3.0.0/other");
        let check=|current:&str,sums:&str|feed_check(current,|endpoint,asset|{
            if !asset{return Ok(feed.as_bytes().to_vec())}
            assert!(endpoint.ends_with("/download/v2.1.0-beta.10/checksums.sha256"));
            Ok(sums.as_bytes().to_vec())
        }).unwrap();
        assert!(check("2.1.0","").url.is_none());
        assert!(check("2.0.0",&format!("{}  other.exe","a".repeat(64))).installer.is_none());
        let view=check("2.0.0",&format!("{}  Buddy-Setup-x64.exe","a".repeat(64)));
        assert!(view.url.unwrap().ends_with("v2.1.0-beta.10"));
        assert!(!verified(&view.installer.unwrap(),b"wrong"));
    }

    #[test]
    fn stable_promotes_beta() {
        assert!(order("0.1.1") > order("0.1.1-beta.41"));
        assert!(order("2.0.0-beta.10") > order("2.0.0-beta.2"));
        assert!(order("1.0.1.2").is_none());
    }

    #[test]
    fn finds_the_highest_published_version_across_pages() {
        let mut first = vec![github("v1.2.0-beta.9", false, &[]); PAGE_SIZE];
        first[0] = github("v9.0.0", true, &[]);
        first[1] = github("nightly", false, &[]);
        let release = latest_github_release(|page| {
            let rows = match page {
                1 => first.clone(),
                2 => vec![github("v1.2.0-beta.12", false, &INSTALLERS[..1])],
                _ => panic!("unexpected extra page"),
            };
            Ok(serde_json::to_vec(&rows).unwrap())
        }).unwrap();
        let update = github_update(release, "1.2.0-beta.10","").unwrap();
        assert_eq!(update.status, "Buddy 1.2.0-beta.12 is available.");
        assert_eq!(update.url.unwrap(), format!("https://github.com/{REPO}/releases/download/v1.2.0-beta.12/Buddy-Setup-x64.exe"));
    }

    #[test]
    fn falls_back_to_release_page_and_never_offers_a_downgrade() {
        let mut release = github("v1.2.0", false, &INSTALLERS[..1]);
        release["assets"][0]["state"] = json!("open");
        let check = |current| github_update(Releases{versioned:serde_json::from_value(release.clone()).unwrap(),preview:None}, current,"").unwrap();
        assert_eq!(check("1.2.0-beta.50").url.unwrap(), format!("https://github.com/{REPO}/releases/tag/v1.2.0"));
        assert!(check("1.2.0").url.is_none());
        assert!(check("1.2.1").url.is_none());
        assert!(latest_github_release(|_| Ok(b"[]".to_vec())).is_err());
        assert!(latest_github_release(|_| Ok(b"{}".to_vec())).is_err());
    }

    #[test]
    fn newer_previews_only_for_matching_betas(){
        let mut preview=github("preview-abc1234",false,&INSTALLERS[..1]);
        preview["created_at"]=json!("2026-12-09T12:00:00Z");
        let rows=vec![preview,github("v1.0.0-beta.4",false,&[])];
        let check=|version,built|github_update(latest_github_release(|_|Ok(serde_json::to_vec(&rows).unwrap())).unwrap(),version,built).unwrap().url;
        assert!(check("1.0.0-beta.4","2026-12-01").unwrap().contains("preview-abc1234"));
        assert!(check("1.0.0-beta.4","2026-12-10").is_none());
        assert!(check("1.0.0","2026-12-01").is_none());
        assert!(check("1.0.0-beta.5","2026-12-01").is_none());
    }
    #[test]
    #[ignore="live GitHub installer transfer, no execution"]
    fn live_update_download(){
        unsafe{windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED).unwrap();}
        let latest=github_check("0.1.1-beta.58","2026-12-02T00:00:00Z").unwrap();
        let installer=latest.installer.unwrap();
        let mut bytes=fetch_installer(&installer).unwrap();
        println!("Verified {} bytes from {}",bytes.len(),installer.url);
        let feed=resolve_release(Err("HTTP 403".into()),"0.1.1-beta.58","").unwrap();
        let backup=feed.installer.unwrap();
        assert!(verified(&backup,&bytes));
        println!("Verified automatic HTTP 403 fallback and checksum for {}",backup.url);
        bytes[0]^=1;
        assert!(!verified(&installer,&bytes));
        let current=github_check(env!("CARGO_PKG_VERSION"),&build_date()).unwrap();
        println!("{}",current.status);
        unsafe{windows::Win32::System::WinRT::RoUninitialize();}
    }
    #[test]
    fn custom_manifest_keeps_its_own_download_address() {
        let _com = unsafe { windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED) };
        let result = manifest_update(br#"{"version":"2.0.0","url":"https://example.org/download"}"#, "1.0.0").unwrap();
        assert_eq!(result.url.as_deref(), Some("https://example.org/download"));
        assert!(manifest_update(br#"{"version":"2.0.0","url":"file:///test"}"#, "1.0.0").is_err());
        if _com.is_ok() { unsafe { windows::Win32::System::WinRT::RoUninitialize() }; }
    }
}
