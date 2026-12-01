// The producer opens a Media Foundation symbolic link. Enumerate the same
// capture devices without opening a camera or requiring output registration.
use super::helper;
use serde_json::Value;
use windows::{
    core::{GUID, PWSTR},
    Win32::{Media::MediaFoundation::*, System::Com::*},
};

pub(crate) type InputOptions = Vec<(String, String)>;

#[derive(Clone, PartialEq)]
pub(crate) enum InputList {
    Cameras,
    Formats(String),
}

impl InputList {
    pub(crate) fn options(&self) -> Result<InputOptions, String> {
        match self {
            Self::Cameras => {
                let rows = cameras().map_err(|e| format!("Windows could not list camera inputs: {e}"))?;
                if rows.is_empty() {
                    return Err("No camera inputs found. Connect a webcam and choose input again.".into());
                }
                Ok(rows)
            }
            Self::Formats(device) => {
                let exe = helper::installed().or_else(|_| helper::installer())
                    .map_err(|_| "Install the Buddy Camera component to list input formats.")?;
                let response = helper::query(&exe, &["--modes", device], 15)?;
                let modes = response["modes"].as_array().ok_or("The camera returned an invalid format list.")?;
                let mut rows = vec![("-1".into(), "Automatic".into())];
                rows.extend(modes.iter().filter_map(format_option));
                Ok(rows)
            }
        }
    }
}

fn format_option(mode: &Value) -> Option<(String, String)> {
    let index = i32::try_from(mode["index"].as_u64()?).ok()?;
    let fps = mode["numerator"].as_f64()? / mode["denominator"].as_f64()?.max(1.);
    let (width, height) = (mode["width"].as_u64()?, mode["height"].as_u64()?);
    let format = mode["format"].as_str().unwrap_or("");
    Some((index.to_string(), format!("{width} × {height} · {fps:.1} fps · {format}")))
}

fn cameras() -> windows::core::Result<InputOptions> {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let result = MFStartup(MF_VERSION, MFSTARTUP_FULL).and_then(|()| {
            let sources = capture_sources();
            let _ = MFShutdown();
            sources
        });
        CoUninitialize();
        result
    }
}

unsafe fn capture_sources() -> windows::core::Result<InputOptions> {
    let mut attributes = None;
    MFCreateAttributes(&mut attributes, 1)?;
    let attributes = attributes.unwrap();
    attributes.SetGUID(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID)?;
    let mut devices = std::ptr::null_mut();
    let mut count = 0;
    MFEnumDeviceSources(&attributes, &mut devices, &mut count)?;

    let text = |device: &IMFActivate, key: &GUID| {
        let mut value = PWSTR::null();
        let mut len = 0;
        device.GetAllocatedString(key, &mut value, &mut len).ok()?;
        Some(super::audio::take_text(value))
    };
    let mut rows = Vec::new();
    for i in 0..count as usize {
        let Some(device) = (*devices.add(i)).take() else { continue };
        let Some(id) = text(&device, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK) else { continue };
        if id.is_empty() { continue }
        let name = text(&device, &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME)
            .filter(|s| !s.is_empty()).unwrap_or_else(|| id.clone());
        if !name.contains("Buddy Camera") {
            rows.push((id, name));
        }
    }
    CoTaskMemFree(Some(devices.cast()));
    Ok(rows)
}
