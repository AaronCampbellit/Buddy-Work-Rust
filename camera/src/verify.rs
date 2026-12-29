use super::*;
use std::{thread::sleep, time::Duration};
use windows::Win32::System::Com::*;
fn wait(h: &mut Host, count: usize) -> Result<()> {
    for _ in 0..180 {
        h.tick();
        if h.server.count() == count {
            return Ok(())
        }
        sleep(Duration::from_millis(10))
    }
    fail("Timed out waiting for sample demand")
}

pub fn demand(device: Selection) -> Result<Value> {
    unsafe {
        let m = Mode::new(640, 360, 30000, 1001)?;
        let mut h = Host::new(device, Some(m), "", false, true, false, true)?;
        let module = load_source(&root()?.join("BuddyCameraSource.dll"))?;
        let get: unsafe extern "system" fn(*const GUID, *const GUID, *mut *mut std::ffi::c_void) -> HRESULT = std::mem::transmute(GetProcAddress(module,
        s!("DllGetClassObject")).ok_or(E_FAIL)?);
        let mut ptr = std::ptr::null_mut();
        get(&CLASS, &IClassFactory::IID, &mut ptr).ok()?;
        let factory = IClassFactory::from_raw(ptr);
        let make = || -> Result<(Device, IMFSourceReader)> {
            let activation: IMFActivate = factory.CreateInstance(None)?;
            configure(&activation, &h.server.name, m, true)?;
            let source = Device(activation.ActivateObject()?);
            let r = reader(&source.0, None)?;
            Ok((source, r))
        };
        let (a, ra) = make()?;
        let (b, rb) = make()?;
        check(h.status()["captureStarts"] == 0)?;
        read(&ra)?;
        wait(&mut h, 1)?;
        h.tick();
        read(&rb)?;
        wait(&mut h, 2)?;
        check(h.status()["captureStarts"] == 1)?;
        let mut last = None;
        let mut seen = false;
        for _ in 0..6 {
            h.tick();
            let (s, t) = read(&ra)?;
            let v = buffer(&s, m)?;
            seen |= v != m.black();
            if let Some(prev) = last {
                check(t>prev)?
            }
            last = Some(t);
            check(matches!(s.GetSampleDuration()?, 333666|333667))?;
        }
        check(seen)?;
        h.command("freeze")?;
        let before = h.server.shared.output.lock().unwrap().pixels();
        sleep(Duration::from_millis(50));
        h.tick();
        check(*before == *h.server.shared.output.lock().unwrap().pixels())?;
        h.command("resume")?;
        a.0.Stop()?;
        wait(&mut h, 1)?;
        h.command("camera-off")?;
        check(h.status()["capturing"] == false)?;
        read(&rb)?;
        h.command("camera-on")?;
        h.tick();
        check(h.status()["captureStarts"] == 2)?;
        b.0.Stop()?;
        wait(&mut h, 0)?;
        h.tick();
        check(h.status()["frames"] == 0)?;
        let pd = b.0.CreatePresentationDescriptor()?;
        let pos = StructuredStorage::PROPVARIANT::default();
        b.0.Start(&pd, std::ptr::null(), &pos)?;
        wait(&mut h, 1)?;
        h.tick();
        check(h.status()["captureStarts"] == 3)?;
        b.0.Stop()?;
        wait(&mut h, 0)?;
        h.command("preview")?;
        h.tick();
        check(h.status()["capturing"] == true)?;
        h.command("preview-clear")?;
        h.tick();
        check(h.status()["capturing"] == false)?;
        h.command("standby")?;
        check(h.command("freeze").is_err())?;
        drop((ra, rb, a, b));
        Ok(json!({
            "ok": true, "twoReaders": true, "demand": true, "restart": true, "freeze": true, "cameraOff": true, "preview": true, "standby": true, "rationalTiming": true, "nonBlackSamples": true
        }))
    }
}

pub fn quality() -> Result<Value> {
    let mut matte = Matte::default();
    let mut mask = vec![0.;N];
    let guide = vec![0.;N];
    for row in 20..140 {
        mask[row*192+20..row*192+120].fill(1.)
    }
    mask[5] = 1.;
    for y in 140..150 {
        mask[y*192+130..y*192+140].fill(1.)
    }
    matte.refine(&mut mask, &guide, 1000);
    check(mask[5] == 0. && mask[145*192+132] == 1.)?;
    let i = 50*192+50;
    mask[i] = 0.9;
    matte.refine(&mut mask, &guide, 1033);
    check(mask[i]>0.9)?;
    let mut moved = guide.clone();
    moved[i+1] = 1.;
    mask[i] = 0.85;
    matte.refine(&mut mask, &moved, 1066);
    check(mask[i] == 0.85)?;
    mask.fill(0.);
    matte.refine(&mut mask, &moved, 1099);
    check(mask[i] == 0.)?;
    mask.fill(0.1);
    matte.refine(&mut mask, &moved, 1500);
    check(mask[i] == 0.1)?;
    let m = Mode::new(64, 48, 30, 1)?;
    let mut f = m.black();
    let saved = f.clone();
    let replacement = vec![44;f.len()];
    mask.fill(1.);
    background(&mut f, m, &mask, &guide, None);
    check(f == saved)?;
    mask.fill(0.);
    background(&mut f, m, &mask, &guide, Some(&replacement));
    check(f == replacement)?;
    let canvas = Mode::new(1920, 1080, 30, 1)?;
    let (wide, _) = drawing::plate_size(canvas, "WWWW")?;
    let (thin, _) = drawing::plate_size(canvas, "iiii")?;
    let (long, font) = drawing::plate_size(canvas, &"W".repeat(120))?;
    check(wide.w>thin.w+60 && long.w <= 1868 && long.h<wide.h)?;
    Ok(json!({
        "ok": true, "longCaptionFits": true, "captionFont1080p": font, "speckRemoved": true, "separateHandRetained": true, "staticFlickerReduced": true, "motionUsesCurrentFrame": true, "noDepartureTrail": true, "expiredHistoryReset": true, "foregroundPreserved": true, "backgroundReplaced": true
    }))
}

pub fn background_test(file: &str, out: &str, device: Option<Selection>) -> Result<Value> {
    let m = Mode::new(1920, 1080, 30, 1)?;
    let f = drawing::render(m, file, false, 0, "", 0, false, false)?.0;
    let back = drawing::render(m, "", false, 0x2860a0, "", 0, false, false)?.0;
    let quality = quality()?;
    let off_unloaded = unsafe { GetModuleHandleW(w!("onnxruntime.dll")).is_err() };
    let mut model = onnx::Model::new()?;
    let (mask, _) = model.mask(&f, m)?;
    let people = mask.iter().filter(|&&a|a>0.8).count();
    let room = mask.iter().filter(|&&a|a<0.2).count();
    check(people>N/30 && room>N/3)?;
    let dir = Path::new(out);
    std::fs::create_dir_all(dir).map_err(|_|E_FAIL)?;
    let save = |tag: &str, v: &[u8]|std::fs::write(dir.join(format!("{tag}.json")), json!({
        "ok": true, "preview": drawing::preview(v, m)
    }).to_string()).map_err(|_|E_FAIL);
    save("original", &f)?;
    let mut test = |name: &str, repl: Option<&[u8]>| -> Result<Value> {
        let mut history = Matte::default();
        let mut times = vec![];
        for i in 0..30 {
            let mut frame = f.clone();
            let start = std::time::Instant::now();
            let (mut mask, g) = model.mask(&f, m)?;
            history.refine(&mut mask, &g, i*33);
            background(&mut frame, m, &mask, &g, repl);
            times.push(start.elapsed().as_secs_f64()*1000.);
            if i == 29 {
                check(frame != f)?;
                save(name, &frame)?;
            }
        }
        Ok(json!({
            "meanMs": times.iter().sum::<f64>()/30., "maxMs": times.into_iter().fold(0f64, f64::max)
        }))
    };
    let blur = test("blur", None)?;
    let replace = test("replace", Some(&back))?;
    let mut physical = Value::Null;
    if let Some(device) = device {
        let mut input = Input::new(device, None)?;
        let actual = input.m;
        check(actual.w == m.w && actual.h == m.h)?;
        let replacement = drawing::render(actual, file, false, 0, "", 0, false, false)?.0;
        let mut history = [Matte::default(), Matte::default()];
        let mut times = [0.0; 2];
        let mut foreground = 0;
        for i in 0..30 {
            let source = input.frame()?;
            for k in 0..2 {
                let mut frame = source.to_vec();
                let start = std::time::Instant::now();
                let (mut mask, g) = model.mask(source, actual)?;
                if k == 0 { foreground += mask.iter().filter(|&&p| p > 0.8).count(); }
                history[k].refine(&mut mask, &g, i * 33);
                background(&mut frame, actual, &mask, &g, (k == 1).then_some(&replacement));
                std::hint::black_box(&frame);
                times[k] += start.elapsed().as_secs_f64() * 1000.0;
            }
            sleep(Duration::from_millis(10));
        }
        physical = json!({
            "frames":30, "width":actual.w, "height":actual.h,
            "blurMeanMs":times[0]/30.0, "replaceMeanMs":times[1]/30.0,
            "meanPersonFraction":foreground as f64 / (30*N) as f64, "imagesSaved":false
        });
    }
    Ok(json!({
        "ok":true, "personPixels":people, "backgroundPixels":room,
        "foregroundPreserved":quality["foregroundPreserved"],
        "backgroundReplaced":quality["backgroundReplaced"],
        "offLoadsNoRuntime":off_unloaded, "blur":blur, "replace":replace, "physical":physical
    }))
}
