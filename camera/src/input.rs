use crate::{common::*, drawing};
use windows::{core::*, Win32::{Foundation::*, Media::MediaFoundation::*, System::Com::*}};
use serde_json::{json, Value};
use std::{ptr::null_mut, sync::mpsc::{self, Receiver, SyncSender}, time::{Instant, Duration}};

pub const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
pub fn mode_json(m: Mode) -> Value {
    json!({
        "width": m.w, "height": m.h, "numerator": m.num, "denominator": m.den
    })
}

fn video_attrs() -> Result<IMFAttributes> {
    let a = attrs()?;
    unsafe {
        a.SetGUID(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID)?;
    }
    Ok(a)
}

pub fn devices() -> Result<Vec<(String, String)>> {
    unsafe {
        let mut p = null_mut();
        let mut n = 0;
        MFEnumDeviceSources(&video_attrs()?, &mut p, &mut n)?;
        let mut list = vec![];
        for i in 0..n {
            if let Some(a) = (*p.add(i as usize)).take() {
                if let (Ok(id), Ok(name)) = (string(&a, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK), string(&a,
                &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME)) {
                    list.push((id, name));
                }
            }
        }
        CoTaskMemFree(Some(p.cast()));
        Ok(list)
    }
}

pub struct Device(pub IMFMediaSource);
impl Drop for Device {
    fn drop(&mut self) {
        unsafe {
            let _ = self.0.Shutdown();
        }
    }
}

fn open(id: &str, shared: bool) -> Result<Device> {
    unsafe {
        let a = video_attrs()?;
        a.SetString(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK, &HSTRING::from(id))?;
        if shared {
            a.SetUINT32(&GUID::from_u128(0x44d1a9bc_2999_4238_ae43_0730ceb2ab1b), MFSensorDeviceMode_Shared.0 as _)?
        }
        Ok(Device(MFCreateDeviceSource(&a)?))
    }
}

pub fn reader(source: &IMFMediaSource, cb: Option<&IMFSourceReaderCallback>) -> Result<IMFSourceReader> {
    unsafe {
        let a = attrs()?;
        a.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
        a.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
        if let Some(c) = cb {
            a.SetUnknown(&MF_SOURCE_READER_ASYNC_CALLBACK, c)?;
            a.SetUINT32(&MF_LOW_LATENCY, 1)?;
        }
        let r = MFCreateSourceReaderFromMediaSource(source, &a)?;
        r.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as _, false)?;
        r.SetStreamSelection(VIDEO, true)?;
        Ok(r)
    }
}

pub fn modes(id: &str) -> Result<Value> {
    unsafe {
        let s = open(id, false)?;
        let r = reader(&s.0, None)?;
        let mut list = vec![];
        for i in 0.. {
            let t = match r.GetNativeMediaType(VIDEO, i) {
                Ok(t) => t, Err(e)if e.code() == MF_E_NO_MORE_TYPES => break, Err(e) => return Err(e)
            };
            if let Ok(m) = Mode::read(&t) {
                let mut v = mode_json(m);
                v["index"] = json!(i);
                v["format"] = json!(format!("{{{:?}}}", t.GetGUID(&MF_MT_SUBTYPE)?));
                list.push(v);
            }
        }
        Ok(json!({
            "ok": true, "modes": list
        }))
    }
}

pub fn buffer(sample: &IMFSample, m: Mode) -> Result<Vec<u8>> {
    unsafe {
        let b = sample.ConvertToContiguousBuffer()?;
        let mut v = vec![0;m.bytes()];
        if let Ok(two) = b.cast::<IMF2DBuffer>() {
            two.ContiguousCopyTo(&mut v)?
        } else {
            let mut p = null_mut();
            let mut n = 0;
            b.Lock(&mut p, None, Some(&mut n))?;
            if n as usize != v.len() {
                b.Unlock()?;
                return fail("Unexpected camera frame layout")
            }
            std::ptr::copy_nonoverlapping(p, v.as_mut_ptr(), v.len());
            b.Unlock()?;
        }
        Ok(v)
    }
}

pub fn read(r: &IMFSourceReader) -> Result<(IMFSample, i64)> {
    unsafe {
        for _ in 0..100 {
            let (mut sample, mut time, mut flags) = (None, 0, 0);
            r.ReadSample(VIDEO, 0, None, Some(&mut flags), Some(&mut time), Some(&mut sample))?;
            if flags&3 != 0 {
                return fail("Camera stream stopped")
            }
            if let Some(s) = sample {
                return Ok((s, time))
            }
        }
        fail("No sample returned")
    }
}

pub fn probe(id: Option<&str>, shared: bool, count: u32) -> Result<()> {
    unsafe {
        let (id, _) = devices()?.into_iter().find(|(i, n)|id.map_or_else( || n.contains("Buddy Camera"), |v|v == i)).ok_or_else( || Error::new(E_FAIL,
        "Camera unavailable"))?;
        let d = open(&id, shared)?;
        let r = reader(&d.0, None)?;
        let t = if shared {
            r.GetCurrentMediaType(VIDEO)?
        } else {
            r.GetNativeMediaType(VIDEO, 0)?
        };
        t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
        r.SetCurrentMediaType(VIDEO, None, &t)?;
        let m = Mode::read(&t)?;
        println!("{}", json!({
            "ok": true, "probeMode": mode_json(m)
        }));
        for i in 0..count {
            let (s, stamp) = read(&r)?;
            let f = buffer(&s, m)?;
            let hash = f.iter().fold(14695981039346656037u64, |a, &b|(a^b as u64).wrapping_mul(1099511628211));
            let samples = [(0, 0), (50, 50), (85, 85), (90, 10), (5, 93)].map(|(x, y)| {
                let (x, y) = (m.w*x/100, m.h*y/100);
                let q = (m.h+y/2)*m.w+(x&!1);
                [f[y*m.w+x], f[q], f[q+1]]
            });
            println!("{}", json!({
                "frame": i, "bytes": f.len(), "timestamp": stamp, "duration": s.GetSampleDuration().unwrap_or(0), "hash": hash.to_string(), "samples": samples
            }));
        }
        Ok(())
    }
}

struct Packet(Option<IMFSample>);
// The MF asynchronous reader dispatches free-threaded samples on MTA workers.
unsafe impl Send for Packet {
}
#[implement(IMFSourceReaderCallback)]
struct Callback(SyncSender<Result<Packet>>);
impl IMFSourceReaderCallback_Impl for Callback_Impl {
    fn OnReadSample(&self, hr: HRESULT, _: u32, flags: u32, _: i64, s: Ref<IMFSample>) -> Result<()> {
        let packet = hr.ok().and_then(|_|if flags&0x33 != 0 {
            fail("Camera source changed format or stopped")
        } else {
            Ok(Packet(s.as_ref().cloned()))
        });
        let _ = self.0.try_send(packet);
        Ok(())
    }
    fn OnFlush(&self, _: u32) -> Result<()> {
        Ok(())
    }
    fn OnEvent(&self, _: u32, _: Ref<IMFMediaEvent>) -> Result<()> {
        Ok(())
    }
}

struct Camera {
    r: IMFSourceReader, rx: Receiver<Result<Packet>>, _device: Device
}

impl Drop for Camera {
    fn drop(&mut self) {
        unsafe {
            let _ = self.r.Flush(VIDEO);
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Selection {
    pub id: String, pub index: i32, pub screen: bool
}

pub struct Input {
    pub sel: Selection, pub m: Mode, cam: Option<Camera>, area: RECT, updated: Instant, last: Vec<u8>
}

impl Input {
    pub fn new(sel: Selection, color: Option<Mode>) -> Result<Self> {
        unsafe {
            let mut area = RECT::default();
            let (mut m, cam) = if sel.screen {
                area = drawing::displays().into_iter().find(|(id, _)|*id == sel.id).ok_or_else( || Error::new(E_FAIL, "Display unavailable"))?.1;
                (Mode::new((area.right-area.left) as usize&!1, (area.bottom-area.top) as usize&!1, 30, 1)?, None)
            } else {
                if !devices()?.iter().any(|(id, name)|*id == sel.id && !name.contains("Buddy Camera")) {
                    return fail("Choose an available input camera")
                }
                let device = open(&sel.id, false)?;
                let (tx, rx) = mpsc::sync_channel(2);
                let cb: IMFSourceReaderCallback = Callback(tx).into();
                let r = reader(&device.0, Some(&cb))?;
                let native = if sel.index<0 {
                    r.GetCurrentMediaType(VIDEO).or_else(|_|r.GetNativeMediaType(VIDEO, 0))?
                } else {
                    let ty = r.GetNativeMediaType(VIDEO, sel.index as _)?;
                    r.cast::<IMFSourceReaderEx>()?.SetNativeMediaType(VIDEO, &ty)?;
                    ty
                };
                (Mode::read(&native)?, Some(Camera {
                    r, rx, _device: device
                }))
            };
            if let Some(c) = color {
                m.matrix = c.matrix;
                m.full = c.full;
            }
            if let Some(c) = &cam {
                c.r.SetCurrentMediaType(VIDEO, None, &m.media()?)?;
                let ty = c.r.GetCurrentMediaType(VIDEO)?;
                if !m.same(Mode::read(&ty)?) || ty.GetGUID(&MF_MT_SUBTYPE)? != MFVideoFormat_NV12 {
                    return fail("Camera rejected requested NV12 mode")
                }
                c.r.ReadSample(VIDEO, 0, None, None, None, None)?;
            }
            let mut v = Self {
                sel, m, cam, area, updated: Instant::now(), last: vec![]
            };
            v.frame()?;
            Ok(v)
        }
    }
    pub fn frame(&mut self) -> Result<&[u8]> {
        unsafe {
            if let Some(c) = &self.cam {
                loop {
                    let packet = if self.last.is_empty() {
                        let wait = Duration::from_secs(5).saturating_sub(self.updated.elapsed());
                        if wait.is_zero() {
                            return fail("No input frames")
                        }
                        c.rx.recv_timeout(wait).map_err(|_|Error::new(E_FAIL, "Input camera timeout"))??
                    } else {
                        match c.rx.try_recv() {
                            Ok(p) => p?, Err(mpsc::TryRecvError::Empty) => break, Err(_) => return fail("Input closed")
                        }
                    };
                    c.r.ReadSample(VIDEO, 0, None, None, None, None)?;
                    if let Some(sample) = packet.0 {
                        self.last = buffer(&sample, self.m)?;
                        self.updated = Instant::now();
                        break
                    }
                }
                if self.updated.elapsed()>Duration::from_secs(3) {
                    return fail("Stale camera frame")
                }
            } else {
                self.last = drawing::screen(self.area, self.m)?;
            }
            Ok(&self.last)
        }
    }
}
