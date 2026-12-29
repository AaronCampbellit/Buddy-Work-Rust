mod install;
mod common;
mod pixels;
mod onnx;
mod bench;
mod input;
mod drawing;
mod scene;
mod transport;
mod host;
mod verify;
use common::*;
use pixels::*;
use input::*;
use scene::*;
use host::Host;
use windows::{core::*, Win32::{Foundation::*, Media::MediaFoundation::*, System::{LibraryLoader::*, Registry::*}}};
use serde_json::{Value, json};
use std::{path::{Path, PathBuf}, io::BufRead, sync::mpsc::{self, RecvTimeoutError}, thread};

fn root() -> Result<PathBuf> {
    Ok(std::env::current_exe().map_err(|_|E_FAIL)?.parent().ok_or(E_FAIL)?.into())
}

fn load_source(path: &Path) -> Result<HMODULE> {
    unsafe {
        LoadLibraryExW(&HSTRING::from(path.as_os_str()), None, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR|LOAD_LIBRARY_SEARCH_SYSTEM32)
    }
}

fn configure(a: &IMFAttributes, name: &str, m: Mode, demand: bool) -> Result<()> {
    unsafe {
        a.SetString(&PIPE, &HSTRING::from(name))?;
        a.SetBlob(&MODE, &m.blob())?;
        a.SetUINT32(&DEMAND, demand as u32)
    }
}

fn camera(name: &str, persistent: bool) -> Result<IMFVirtualCamera> {
    unsafe {
        MFCreateVirtualCamera(MFVirtualCameraType_SoftwareCameraSource, if persistent {
            MFVirtualCameraLifetime_System
        } else {
            MFVirtualCameraLifetime_Session
        },
        MFVirtualCameraAccess_CurrentUser, &HSTRING::from(name), &HSTRING::from(CLSID), None)
    }
}

fn error(e: Error) -> Value {
    json!({
        "ok": false, "message": e.to_string()
    })
}

fn run(mut h: Host, name: &str, persistent: bool, offline: bool) -> Result<Value> {
    let camera = if offline {
        None
    } else {
        let cam = camera(name, persistent)?;
        configure(&cam, &h.server.name, h.m, h.demand)?;
        unsafe {
            cam.Start(None)?
        };
        Some(cam)
    };
    println!("{}", h.status());
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(std::result::Result::ok) {
            if tx.send(line).is_err() {
                break
            }
        }
    });
    let mut remove = !persistent;
    loop {
        let wait = h.tick();
        match rx.recv_timeout(wait) {
            Ok(line) => match line.as_str() {
                "detach" => break, "stop" => {
                    remove = true;
                    break
                },
                _ => println!("{}", h.command(&line).unwrap_or_else(error))
            },
            Err(RecvTimeoutError::Timeout) => {
            },
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    if let Some(cam) = camera {
        unsafe {
            if remove {
                let _ = cam.Stop();
                cam.Remove()?;
            }
            cam.Shutdown()?;
        }
    }
    Ok(json!({
        "ok": true, "state": "stopped"
    }))
}

fn size(s: &[&str]) -> Result<Mode> {
    Mode::new(number(s[0])?, number(s[1])?, number(s[2])?, number(s[3])?)
}

fn selection(id: &str, index: &str) -> Result<Selection> {
    let index = number(index)?;
    check(index >= -1 && !id.is_empty())?;
    Ok(Selection {
        id: id.into(), index, screen: false
    })
}

fn dispatch(args: &[&str]) -> Result<Option<Value>> {
    let _runtime = Runtime::enter()?;
    let result = match args {
        ["--install"|"--install-elevated"] => install::install(args[0] == "--install-elevated")?,
        ["--benchmark", data, out] => {
            bench::benchmark(Path::new(data), Path::new(out))?;
            json!({
                "ok": true
            })
        },
        ["--self-test-demand"] => verify::demand(Selection::default())?,
        ["--self-test-demand", id] => verify::demand(selection(id,"-1")?)?,
        ["--self-test-quality"] => verify::quality()?,
        ["--self-test-background", file, out] => verify::background_test(file, out, None)?,
        ["--self-test-background", file, out, id, index] =>
            verify::background_test(file, out, Some(selection(id,index)?))?,
        ["--list"|"--list-all"] => json!({
            "ok": true, "devices": devices()?.into_iter().filter(|(_, name)|args[0] == "--list-all" || !name.contains("Buddy Camera")).map(|(id, name)|json!({
                "id": id, "name": name
            })).collect::<Vec<_>>()
        }),
        ["--modes", id] => modes(id)?,
        ["--screens"] => json!({
            "ok": true, "screens": drawing::displays().into_iter().map(|(id, r)| {
                let (w, h) = (r.right-r.left, r.bottom-r.top);
                json!({
                    "id": id, "name": format!("{id} - {w} x {h}"), "width": w, "height": h
                })
            }).collect::<Vec<_>>()
        }),
        ["--status"] => unsafe {
            let mut h = HKEY::default();
            let key = HSTRING::from(format!(r"Software\Classes\CLSID\{CLSID}\InprocServer32"));
            let installed = RegOpenKeyExW(HKEY_LOCAL_MACHINE, &key, None, KEY_READ, &mut h).is_ok();
            if installed {
                let _ = RegCloseKey(h);
            }
            json!({
                "ok": true, "state": "stopped", "installed": installed
            })
        },
        ["--preview", file, standby] => Host::new(Selection::default(), Some(Mode::new(1920, 1080, 1, 1)?), "", false, false, false,
        true)?.draft(file, *standby == "1", true)?,
        ["--probe", count]|["--probe", count, "--shared"] => {
            probe(None, args.len() == 3, number(count)?)?;
            return Ok(None)
        },
        ["--probe-watch"|"--probe-device", id, count] => {
            probe(Some(id), args[0] == "--probe-watch", number(count)?)?;
            return Ok(None)
        },
        ["--remove-available", rest @ ..] if rest.len() <= 1 => unsafe {
            let cam = camera(rest.first().copied().unwrap_or("Buddy Camera"), true)?;
            for action in [cam.Stop(), cam.Remove()] {
                if let Err(e) = action {
                    if e.code() != MF_E_INVALIDREQUEST && e.code() != ERROR_NOT_FOUND.to_hresult() {
                        return Err(e)
                    }
                }
            }
            cam.Shutdown()?;
            json!({
                "ok": true, "state": "stopped", "available": false
            })
        },
        ["--run-available", id, index, _, _, _, _, file, enabled] => {
            let h = Host::new(selection(id, index)?, Some(size(&args[3..7])?), file, false, true, true, *enabled != "0")?;
            run(h, "Buddy Camera", true, false)?
        },
        ["--run", id, index, rest @ ..] if rest.len() <= 2 => {
            let h = Host::new(selection(id, index)?, None, rest.first().copied().unwrap_or(""), false, false, false, true)?;
            run(h, rest.get(1).copied().unwrap_or("Buddy Camera"), false, false)?
        },
        ["--test"|"--test-input"|"--test-green-input"|"--test-demand"|"--test-persistent-demand"|"--offline", _, _, _, _, rest @ ..] if rest.len() <= 1 => {
            let demand = args[0].ends_with("demand");
            let persistent = args[0] == "--test-persistent-demand";
            let h = Host::new(Selection {
                index: -1, ..Default::default()
            },
            Some(size(&args[1..5])?), "", args[0] == "--test-green-input", demand, persistent, true)?;
            run(h, rest.first().copied().unwrap_or(if args[0] == "--test" {
                "Buddy Camera"
            } else {
                "Buddy Test Input"
            }), persistent, args[0] == "--offline")?
        },
        _ => return fail("Unknown Buddy Camera command or invalid arguments")
    };
    Ok(Some(result))
}

fn main() {
    let args: Vec<_ >= std::env::args().skip(1).collect();
    match dispatch(&args.iter().map(String::as_str).collect::<Vec<_>>()) {
        Ok(Some(v)) => println!("{v}"), Ok(None) => {
        },
        Err(e) => {
            println!("{}", error(e));
            std::process::exit(1)
        }
    }
}

#[cfg(test)] mod tests;
