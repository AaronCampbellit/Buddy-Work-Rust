#![allow(dead_code)]
use windows::{core::*, Win32::{Foundation::*, Media::MediaFoundation::*, System::{Com::*, IO::*, Threading::*, Pipes::*}, Storage::FileSystem::*}};
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::fs::File;
pub const CLASS: GUID = GUID::from_u128(0x92449f29_f0c0_48fa_a725_5f51eb1d9486);
pub const CLSID: &str = "{92449F29-F0C0-48FA-A725-5F51EB1D9486}";
pub const PIPE: GUID = GUID::from_u128(0x8c20bf49_03cf_4b15_841a_18fa8cb68330);
pub const MODE: GUID = GUID::from_u128(0x8c20bf49_03cf_4b15_841a_18fa8cb68331);
pub const DEMAND: GUID = GUID::from_u128(0x8c20bf49_03cf_4b15_841a_18fa8cb68332);
pub const PREFIX: &str = r"\\.\pipe\BuddyCamera-";
pub const MAGIC: u32 = 0x42435631;
pub fn fail<T>(msg: &str) -> Result<T> {
    Err(Error::new(E_FAIL, msg))
}

pub fn check(b: bool) -> Result<()> {
    if b {
        Ok(())
    } else {
        Err(E_INVALIDARG.into())
    }
}

pub fn attrs() -> Result<IMFAttributes> {
    unsafe {
        let mut a = None;
        MFCreateAttributes(&mut a, 8)?;
        a.ok_or(E_FAIL.into())
    }
}

pub fn string(a: &IMFAttributes, k: &GUID) -> Result<String> {
    unsafe {
        let n = a.GetStringLength(k)?;
        check(n<65536)?;
        let mut v = vec![0;n as usize+1];
        a.GetString(k, &mut v, None)?;
        String::from_utf16(&v[..n as usize]).map_err(|_|E_INVALIDARG.into())
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mode {
    pub w: usize, pub h: usize, pub num: u32, pub den: u32, pub matrix: u32, pub full: bool
}

impl Mode {
    pub fn new(w: usize, h: usize, num: u32, den: u32) -> Result<Self> {
        check(w>0 && h>0 && w.is_multiple_of(2) && h.is_multiple_of(2) && (w as u128)*(h as u128) <= u32::MAX as u128*2/3 && num>0 && den>0 && num as u64 <= 10_000_000*den as u64)?;
        Ok(Self {
            w, h, num, den, matrix: 1, full: false
        })
    }
    pub fn bytes(self) -> usize {
        self.w*self.h*3/2
    }
    pub fn black(self) -> Vec<u8> {
        let mut v = vec![128;self.bytes()];
        v[..self.w*self.h].fill(if self.full {
            0
        } else {
            16
        });
        v
    }
    pub fn time(self, n: u64) -> i64 {
        (n as u128*10_000_000*self.den as u128/self.num as u128) as i64
    }
    pub fn same(self, b: Self) -> bool {
        self.num as u64*b.den as u64 == b.num as u64*self.den as u64 && Self {
            num: b.num, den: b.den, ..self
        }
        == b
    }
    pub fn blob(self) -> Vec<u8> {
        [self.w as u32, self.h as u32, self.num, self.den, self.matrix, self.full as u32].into_iter().flat_map(u32::to_le_bytes).collect()
    }
    pub fn from_blob(a: &IMFAttributes) -> Result<Self> {
        unsafe {
            let mut b = [0;24];
            let mut n = 0;
            a.GetBlob(&MODE, &mut b, Some(&mut n))?;
            check(n == 24)?;
            let u = |i: usize|u32::from_le_bytes(b[i*4..i*4+4].try_into().unwrap());
            let mut m = Self::new(u(0) as _, u(1) as _, u(2), u(3))?;
            m.matrix = u(4);
            m.full = u(5) != 0;
            Ok(m)
        }
    }
    pub fn read(a: &IMFAttributes) -> Result<Self> {
        unsafe {
            let wh = a.GetUINT64(&MF_MT_FRAME_SIZE)?;
            let rate = a.GetUINT64(&MF_MT_FRAME_RATE)?;
            let mut m = Self::new((wh>>32) as _, wh as u32 as _, (rate>>32) as _, rate as u32)?;
            m.matrix = a.GetUINT32(&MF_MT_YUV_MATRIX).unwrap_or(if m.h>576 {
                1
            } else {
                2
            });
            m.full = a.GetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE).ok() == Some(MFNominalRange_0_255.0 as u32);
            Ok(m)
        }
    }
    pub fn media(self) -> Result<IMFMediaType> {
        unsafe {
            let t = MFCreateMediaType()?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
            for (k, a, b) in [(MF_MT_FRAME_SIZE, self.w as u32, self.h as u32), (MF_MT_FRAME_RATE, self.num, self.den),
            (MF_MT_PIXEL_ASPECT_RATIO, 1, 1)] {
                t.SetUINT64(&k, ((a as u64)<<32)|b as u64)?;
            }
            for (k, v) in [(MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32), (MF_MT_YUV_MATRIX, self.matrix),
            (MF_MT_VIDEO_NOMINAL_RANGE, if self.full {
                MFNominalRange_0_255
            } else {
                MFNominalRange_16_235
            }.0 as u32), (MF_MT_DEFAULT_STRIDE, self.w as u32), (MF_MT_SAMPLE_SIZE, self.bytes() as u32), (MF_MT_ALL_SAMPLES_INDEPENDENT,
            1), (MF_MT_FIXED_SIZE_SAMPLES, 1)] {
                t.SetUINT32(&k, v)?;
            }
            Ok(t)
        }
    }
}

pub struct Runtime;
impl Runtime {
    pub fn enter() -> Result<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            if let Err(e) = MFStartup(MF_VERSION, 0) {
                CoUninitialize();
                return Err(e)
            }
            Ok(Self)
        }
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        unsafe {
            let _ = MFShutdown();
            CoUninitialize()
        }
    }
}

pub struct Pipe(pub File);
impl Pipe {
    pub fn handle(&self) -> HANDLE {
        HANDLE(self.0.as_raw_handle())
    }
    pub fn open(name: &str) -> Result<Self> {
        unsafe {
            check(name.starts_with(PREFIX) && name.len() <= 180 && !name[PREFIX.len()..].contains(['\\', '/', '\0']))?;
            let h = CreateFileW(&HSTRING::from(name), GENERIC_READ.0|GENERIC_WRITE.0, FILE_SHARE_NONE, None, OPEN_EXISTING,
            FILE_FLAG_OVERLAPPED|FILE_FLAGS_AND_ATTRIBUTES(0x0011_0000), None)?;
            Ok(Self(File::from_raw_handle(h.0)))
        }
    }
    // All pending operations are cancelled and drained before their stack buffers disappear.
    fn op(&self, ms: u32, invoke: impl FnOnce(HANDLE, *mut OVERLAPPED) -> Result<()>) -> Result<usize> {
        unsafe {
            let h = self.handle();
            let ev = CreateEventW(None, true, false, None)?;
            let mut ov = OVERLAPPED {
                hEvent: ev, ..Default::default()
            };
            let r = ( || {
                if let Err(e) = invoke(h, &mut ov) {
                    if e.code() == ERROR_PIPE_CONNECTED.to_hresult() {
                        return Ok(0)
                    }
                    if e.code() != ERROR_IO_PENDING.to_hresult() {
                        return Err(e)
                    }
                    if WaitForSingleObject(ev, ms) != WAIT_OBJECT_0 {
                        let _ = CancelIoEx(h, Some(&ov));
                        let mut n = 0;
                        let _ = GetOverlappedResult(h, &ov, &mut n, true);
                        return Err(ERROR_TIMEOUT.to_hresult().into())
                    }
                }
                let mut n = 0;
                GetOverlappedResult(h, &ov, &mut n, true)?;
                Ok(n as usize)
            })();
            let _ = CloseHandle(ev);
            r
        }
    }
    pub fn accept(&self) -> Result<()> {
        self.op(250, |h, ov|unsafe {
            ConnectNamedPipe(h, Some(ov))
        }).map(|_|())
    }
    pub fn read(&self, mut buf: &mut [u8], ms: u32) -> Result<()> {
        while !buf.is_empty() {
            let n = self.op(ms, |h, ov|unsafe {
                ReadFile(h, Some(buf), None, Some(ov))
            })?;
            check(n != 0)?;
            buf = &mut buf[n..]
        }
        Ok(())
    }
    pub fn write(&self, mut buf: &[u8]) -> Result<()> {
        while !buf.is_empty() {
            let n = self.op(1000, |h, ov|unsafe {
                WriteFile(h, Some(buf), None, Some(ov))
            })?;
            check(n != 0)?;
            buf = &buf[n..]
        }
        Ok(())
    }
}
