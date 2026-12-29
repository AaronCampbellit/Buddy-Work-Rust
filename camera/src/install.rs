//! Explicit install commands only. Tests and normal camera startup never register a DLL.
use super::*;
use windows::Win32::{System::{Com::*, Threading::*}, UI::{Shell::*, WindowsAndMessaging::SW_HIDE}};
use std::fs;
fn io<T>(r: std::io::Result<T>) -> Result<T> {
    r.map_err(|e|Error::new(E_FAIL, e.to_string()))
}

pub fn install(elevated: bool) -> Result<Value> {
    unsafe {
        let origin = root()?;
        let exe = io(std::env::current_exe())?;
        if !elevated {
            let file = HSTRING::from(exe.as_os_str());
            let mut info = SHELLEXECUTEINFOW {
                cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as _, fMask: SEE_MASK_NOCLOSEPROCESS,
                lpVerb: w!("runas"), lpFile: PCWSTR(file.as_ptr()), lpParameters: w!("--install-elevated"), nShow: SW_HIDE.0, ..Default::default()
            };
            ShellExecuteExW(&mut info)?;
            let mut code = 1;
            WaitForSingleObject(info.hProcess, INFINITE);
            let result = GetExitCodeProcess(info.hProcess, &mut code);
            let _ = CloseHandle(info.hProcess);
            result?;
            if code != 0 {
                return fail("Buddy Camera installation failed")
            }
        } else {
            let base = SHGetKnownFolderPath(&FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, None)?;
            let pf = base.to_string();
            CoTaskMemFree(Some(base.0.cast()));
            let target = PathBuf::from(pf?).join("Buddy Camera");
            let assets = ["person-segmentation.onnx", "onnxruntime.dll", "onnxruntime_providers_shared.dll", "ONNX-RUNTIME-LICENSE.txt", "ONNX-RUNTIME-NOTICES.txt", "PERSON-MODEL-LICENSE.txt"];
            for name in assets {
                check(origin.join("ai").join(name).is_file())?;
            }
            let source = origin.join("BuddyCameraSource.dll");
            check(source.is_file())?;
            let version = target.join(format!("source-{{{:?}}}", CoCreateGuid()?));
            io(fs::create_dir_all(target.join("ai")))?;
            io(fs::create_dir(&version))?;
            let dll = version.join("BuddyCameraSource.dll");
            io(fs::copy(source, &dll))?;
            if origin != target {
                for name in assets {
                    io(fs::copy(origin.join("ai").join(name), target.join("ai").join(name)))?;
                }
                io(fs::copy(exe, target.join("BuddyCameraHost.exe")))?;
            }
            let module = load_source(&dll)?;
            let register: unsafe extern "system" fn() -> HRESULT = std::mem::transmute(GetProcAddress(module, s!("DllRegisterServer")).ok_or(E_FAIL)?);
            register().ok()?;
        }
        Ok(json!({
            "ok": true, "installed": true, "state": "stopped"
        }))
    }
}
