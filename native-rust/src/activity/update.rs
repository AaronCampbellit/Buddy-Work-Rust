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
fn get(uri:&Uri, limit:usize)->Result<Vec<u8>,String>{
    use std::ptr::{null,null_mut};
    let host=wide(&uri.Host().map_err(|_|"Invalid host.")?.to_string());
    let target=wide(&format!("{}{}",uri.Path().map_err(|_|"Invalid path.")?,uri.Query().map_err(|_|"Invalid query.")?));
    let port=u16::try_from(uri.Port().map_err(|_|"Invalid port.")?).map_err(|_|"Invalid port.")?;
    unsafe {
        let session=Handle::new(WinHttpOpen(wide("Buddy").as_ptr(),4,null(),null(),0))?;
        if WinHttpSetTimeouts(session.0,10000,10000,10000,10000)==0 {return Err("Unable to set HTTPS timeouts.".into());}
        let conn=Handle::new(WinHttpConnect(session.0,host.as_ptr(),port,0))?;
        let req=Handle::new(WinHttpOpenRequest(conn.0,wide("GET").as_ptr(),target.as_ptr(),null(),null(),null(),0x00800000))?;
        // WINHTTP_OPTION_DISABLE_FEATURE with WINHTTP_DISABLE_REDIRECTS, AUTHENTICATION and COOKIES.
        let mut disable=1u32|2|4;
        if WinHttpSetOption(req.0,63,(&mut disable as *mut u32).cast(),4)==0 || WinHttpSendRequest(req.0,null(),0,null(),0,0,0)==0 || WinHttpReceiveResponse(req.0,null_mut())==0 {return Err("The update channel is unavailable.".into());}
        let mut status=0u32;let mut bytes=4u32;
        if WinHttpQueryHeaders(req.0,19|0x2000_0000,null(),(&mut status as *mut u32).cast(),&mut bytes,null_mut())==0 {return Err("Unable to read the update channel status.".into());}
        if status!=200 {return Err(format!("The update channel returned HTTP {status}. Try again later."));}
        let mut data=Vec::new();let mut buffer=[0u8;8192];
        loop {
            bytes=0;
            if WinHttpReadData(req.0,buffer.as_mut_ptr().cast(),buffer.len() as u32,&mut bytes)==0{return Err("Unable to read update manifest.".into());}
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
const PAGE_SIZE: usize = 50;
const INSTALLERS: [&str; 2] = ["Buddy-Setup-x64.exe", "Buddy-Work-Rust-Setup-x64.exe"];

#[derive(serde::Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    assets: Vec<Asset>,
}

#[derive(serde::Deserialize)]
struct Asset {
    name: String,
    state: String,
}

fn latest_github_release(mut fetch_page: impl FnMut(usize) -> Result<Vec<u8>, String>) -> Result<Release, String> {
    let mut newest = None;
    for page in 1.. {
        let releases: Vec<Release> = serde_json::from_slice(&fetch_page(page)?)
            .map_err(|_| "GitHub returned an invalid release list.")?;
        let last_page = releases.len() < PAGE_SIZE;
        for release in releases {
            if release.draft { continue; }
            let version = release.tag_name.strip_prefix('v').unwrap_or(&release.tag_name);
            let Some(rank) = order(version) else { continue };
            if newest.as_ref().is_none_or(|(best, _)| rank > *best) {
                newest = Some((rank, release));
            }
        }
        if last_page { break; }
    }
    newest.map(|(_, release)| release).ok_or_else(|| "No published Buddy releases with a supported version were found on GitHub.".into())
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

fn github_update(release: Release, current: &str) -> Outcome {
    let tag = &release.tag_name;
    let installer = INSTALLERS.iter().find(|&&name| {
        release.assets.iter().any(|asset| asset.name == name && asset.state == "uploaded")
    });
    let download = match installer {
        Some(name) => format!("https://github.com/{REPO}/releases/download/{tag}/{name}"),
        None => format!("https://github.com/{REPO}/releases/tag/{tag}"),
    };
    compare(tag.strip_prefix('v').unwrap_or(tag), download, current)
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
        let data = get(&url(&endpoint.to_string_lossy())?, 64 * 1024)?;
        return manifest_update(&data, current);
    }
    let release = latest_github_release(|page| {
        let endpoint = format!("https://api.github.com/repos/{REPO}/releases?per_page={PAGE_SIZE}&page={page}");
        get(&url(&endpoint)?, 8 * 1024 * 1024)
    })?;
    github_update(release, current)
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
        let update = github_update(release, "1.2.0-beta.10").unwrap();
        assert_eq!(update.status, "Buddy 1.2.0-beta.12 is available.");
        assert_eq!(update.url.unwrap(), format!("https://github.com/{REPO}/releases/download/v1.2.0-beta.12/Buddy-Setup-x64.exe"));
    }

    #[test]
    fn falls_back_to_release_page_and_never_offers_a_downgrade() {
        let mut release = github("v1.2.0", false, &INSTALLERS[..1]);
        release["assets"][0]["state"] = json!("open");
        let check = |current| github_update(serde_json::from_value(release.clone()).unwrap(), current).unwrap();
        assert_eq!(check("1.2.0-beta.50").url.unwrap(), format!("https://github.com/{REPO}/releases/tag/v1.2.0"));
        assert!(check("1.2.0").url.is_none());
        assert!(check("1.2.1").url.is_none());
        assert!(latest_github_release(|_| Ok(b"[]".to_vec())).is_err());
        assert!(latest_github_release(|_| Ok(b"{}".to_vec())).is_err());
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
