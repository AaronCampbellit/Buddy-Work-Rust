#![allow(non_snake_case)]
mod common;
mod attributes;
mod stream;
use common::*;
use stream::*;
use std::{ffi::c_void, ptr::{null, null_mut}, sync::{Arc, Mutex, atomic::{AtomicUsize, Ordering}}};
use windows::{core::*, Win32::{Foundation::*, Media::MediaFoundation::*, System::{Com::{*, StructuredStorage::PROPVARIANT}, LibraryLoader::*, Registry::*}}};

static LIVE: AtomicUsize = AtomicUsize::new(0);
struct Lease;
impl Lease {
    fn new() -> Self {
        LIVE.fetch_add(1, Ordering::SeqCst);
        Self
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        LIVE.fetch_sub(1, Ordering::SeqCst);
    }
}

fn query(i: &impl Interface, id: *const GUID, out: *mut *mut c_void) -> Result<()> {
    unsafe {
        if out.is_null() || id.is_null() {
            return Err(E_POINTER.into())
        }
        *out = null_mut();
        i.query(id, out).ok()
    }
}
#[implement(IClassFactory)]
struct Factory {
    _lease: Lease
}

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(&self, outer: Ref<IUnknown>, id: *const GUID, out: *mut *mut c_void) -> Result<()> {
        if outer.as_ref().is_some() {
            return Err(CLASS_E_NOAGGREGATION.into())
        }
        let a = attrs()?;
        unsafe {
            a.SetGUID(&MFT_TRANSFORM_CLSID_Attribute, &CLASS)?;
        }
        let activation: IMFActivate = Activation {
            attrs: a, source: Mutex::new(None), _lease: Lease::new()
        }.into();
        query(&activation, id, out)
    }
    fn LockServer(&self, lock: BOOL) -> Result<()> {
        if lock.as_bool() {
            LIVE.fetch_add(1, Ordering::SeqCst);
        } else {
            LIVE.fetch_sub(1, Ordering::SeqCst);
        }
        Ok(())
    }
}
#[implement(IMFActivate)]
struct Activation {
    attrs: IMFAttributes, source: Mutex<Option<IMFMediaSource>>, _lease: Lease
}

impl IMFActivate_Impl for Activation_Impl {
    fn ActivateObject(&self, id: *const GUID, out: *mut *mut c_void) -> Result<()> {
        let mut s = self.source.lock().unwrap();
        if s.is_none() {
            *s = Some(Source::create(&self.attrs)?);
        }
        query(s.as_ref().unwrap(), id, out)
    }
    fn ShutdownObject(&self) -> Result<()> {
        if let Some(s) = self.source.lock().unwrap().take() {
            unsafe {
                let _ = s.Shutdown();
            }
        }
        Ok(())
    }
    fn DetachObject(&self) -> Result<()> {
        self.source.lock().unwrap().take();
        Ok(())
    }
}

macro_rules! events {
    ($ty: ty) => {
        impl IMFMediaEventGenerator_Impl for $ty {
            fn GetEvent(&self, f: MEDIA_EVENT_GENERATOR_GET_EVENT_FLAGS) -> Result<IMFMediaEvent> {
                unsafe {
                    self.events.GetEvent(f.0 as u32)
                }
            }
            fn BeginGetEvent(&self, c: Ref<IMFAsyncCallback>, s: Ref<IUnknown>) -> Result<()> {
                unsafe {
                    self.events.BeginGetEvent(c.ok()?, s.as_ref())
                }
            }
            fn EndGetEvent(&self, r: Ref<IMFAsyncResult>) -> Result<IMFMediaEvent> {
                unsafe {
                    self.events.EndGetEvent(r.ok()?)
                }
            }
            fn QueueEvent(&self, t: u32, g: *const GUID, h: HRESULT, v: *const PROPVARIANT) -> Result<()> {
                unsafe {
                    self.events.QueueEventParamVar(t, g, h, v)
                }
            }
        }
    }
}

events!(Source_Impl);
events!(Stream_Impl);
fn signal(q: &IMFMediaEventQueue, e: MF_EVENT_TYPE) -> Result<()> {
    unsafe {
        q.QueueEventParamVar(e.0 as _, &GUID::zeroed(), S_OK, null())
    }
}
#[implement(IMFMediaSourceEx, IMFGetService, IMFSampleAllocatorControl)]
struct Source {
    attrs: IMFAttributes, stream_attrs: IMFAttributes, events: IMFMediaEventQueue, desc: IMFPresentationDescriptor,
    stream: IMFMediaStream2, core: Arc<Core>, state: Mutex<Option<bool>>, _lease: Lease
}

impl Source {
    fn create(config: &IMFAttributes) -> Result<IMFMediaSource> {
        unsafe {
            let m = Mode::from_blob(config)?;
            let name = string(config, &PIPE)?;
            check(name.starts_with(PREFIX) && name.len() <= 180 && !name[PREFIX.len()..].contains(['\\', '/', '\0']))?;
            let a = attrs()?;
            config.CopyAllItems(&a)?;
            let sa = attrs()?;
            sa.SetGUID(&MF_DEVICESTREAM_STREAM_CATEGORY, &GUID::from_u128(0xfb6c4281_0353_11d1_905f_0000c0cc16ba))?;
            sa.SetUINT32(&MF_DEVICESTREAM_STREAM_ID, 0)?;
            sa.SetUINT32(&MF_DEVICESTREAM_FRAMESERVER_SHARED, 1)?;
            sa.SetUINT32(&MF_DEVICESTREAM_ATTRIBUTE_FRAMESOURCE_TYPES, MFFrameSourceTypes_Color.0 as _)?;
            let t = m.media()?;
            let d = MFCreateStreamDescriptor(0, &[Some(t.clone())])?;
            d.GetMediaTypeHandler()?.SetCurrentMediaType(&t)?;
            let desc = MFCreatePresentationDescriptor(Some(&[Some(d.clone())]))?;
            desc.SelectStream(0)?;
            let events = MFCreateEventQueue()?;
            let core = Core::new(m, name, config.GetUINT32(&DEMAND).unwrap_or(0) != 0, events.clone());
            let stream: IMFMediaStream2 = Stream {
                events, core: core.clone(), desc: d, _lease: Lease::new()
            }.into();
            let s: IMFMediaSourceEx = Self {
                attrs: a, stream_attrs: sa, events: MFCreateEventQueue()?, desc, stream, core: core.clone(), state: Mutex::new(Some(false)),
                _lease: Lease::new()
            }.into();
            let owner: IMFMediaSource = s.cast()?;
            core.attach(owner.clone())?;
            Ok(owner)
        }
    }
}

impl IMFMediaSource_Impl for Source_Impl {
    fn GetCharacteristics(&self) -> Result<u32> {
        Ok(MFMEDIASOURCE_IS_LIVE.0 as _)
    }
    fn CreatePresentationDescriptor(&self) -> Result<IMFPresentationDescriptor> {
        if self.state.lock().unwrap().is_none() {
            return Err(MF_E_SHUTDOWN.into())
        }
        unsafe {
            self.desc.Clone()
        }
    }
    fn Start(&self, p: Ref<IMFPresentationDescriptor>, fmt: *const GUID, pos: *const PROPVARIANT) -> Result<()> {
        unsafe {
            if pos.is_null() {
                return Err(E_POINTER.into())
            }
            if (!fmt.is_null() && *fmt != GUID::zeroed()) || !matches!(*(pos as *const u16), 0|20) {
                return Err(MF_E_UNSUPPORTED_TIME_FORMAT.into())
            }
            let mut guard = self.state.lock().unwrap();
            let started = guard.as_mut().ok_or(MF_E_SHUTDOWN)?;
            let pd = p.ok()?;
            check(pd.GetStreamDescriptorCount()? == 1)?;
            let mut selected = BOOL(0);
            let mut desc = None;
            pd.GetStreamDescriptorByIndex(0, &mut selected, &mut desc)?;
            check(selected.as_bool())?;
            let ty = desc.ok_or(E_INVALIDARG)?.GetMediaTypeHandler()?.GetCurrentMediaType()?;
            self.core.prepare(&ty)?;
            self.events.QueueEventParamUnk(if *started {
                MEUpdatedStream
            } else {
                MENewStream
            }.0 as _, &GUID::zeroed(), S_OK, &self.stream)?;
            self.core.start()?;
            *started = true;
            let mut stamp = PROPVARIANT::default();
            (*stamp.Anonymous.Anonymous).vt = windows::Win32::System::Variant::VT_I8;
            (*stamp.Anonymous.Anonymous).Anonymous.hVal = MFGetSystemTime();
            self.events.QueueEventParamVar(MESourceStarted.0 as _, &GUID::zeroed(), S_OK, &stamp)
        }
    }
    fn Stop(&self) -> Result<()> {
        let mut guard = self.state.lock().unwrap();
        let started = guard.as_mut().ok_or(MF_E_SHUTDOWN)?;
        self.core.stop(false)?;
        *started = false;
        signal(&self.events, MESourceStopped)
    }
    fn Pause(&self) -> Result<()> {
        Err(MF_E_INVALID_STATE_TRANSITION.into())
    }
    fn Shutdown(&self) -> Result<()> {
        self.state.lock().unwrap().take().ok_or(MF_E_SHUTDOWN)?;
        self.core.close();
        unsafe {
            self.events.Shutdown()
        }
    }
}

impl IMFMediaSourceEx_Impl for Source_Impl {
    fn GetSourceAttributes(&self) -> Result<IMFAttributes> {
        Ok(self.attrs.clone())
    }
    fn GetStreamAttributes(&self, id: u32) -> Result<IMFAttributes> {
        if id != 0 {
            return Err(MF_E_INVALIDSTREAMNUMBER.into())
        }
        Ok(self.stream_attrs.clone())
    }
    fn SetD3DManager(&self, _: Ref<IUnknown>) -> Result<()> {
        Ok(())
    }
}

impl IMFGetService_Impl for Source_Impl {
    fn GetService(&self, _: *const GUID, _: *const GUID, out: *mut *mut c_void) -> Result<()> {
        if !out.is_null() {
            unsafe {
                *out = null_mut()
            }
        }
        Err(MF_E_UNSUPPORTED_SERVICE.into())
    }
}

impl IMFSampleAllocatorControl_Impl for Source_Impl {
    fn SetDefaultAllocator(&self, id: u32, a: Ref<IUnknown>) -> Result<()> {
        if id != 0 {
            return Err(MF_E_INVALIDSTREAMNUMBER.into())
        }
        self.core.allocator(a.ok()?.cast()?)
    }
    fn GetAllocatorUsage(&self, id: u32, input: *mut u32, usage: *mut MFSampleAllocatorUsage) -> Result<()> {
        if id != 0 {
            return Err(MF_E_INVALIDSTREAMNUMBER.into())
        }
        if input.is_null() || usage.is_null() {
            return Err(E_POINTER.into())
        }
        unsafe {
            *input = 0;
            *usage = MFSampleAllocatorUsage_UsesProvidedAllocator;
        }
        Ok(())
    }
}
#[unsafe(no_mangle)]
unsafe extern "system" fn DllGetClassObject(class: *const GUID, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    if class.is_null() || unsafe {
        *class
    }
    != CLASS {
        return CLASS_E_CLASSNOTAVAILABLE
    }
    let f: IClassFactory = Factory {
        _lease: Lease::new()
    }.into();
    query(&f, iid, out).into()
}

#[unsafe(no_mangle)] extern "system" fn DllCanUnloadNow() -> HRESULT {
    if LIVE.load(Ordering::SeqCst) == 0 {
        S_OK
    } else {
        S_FALSE
    }
}

fn register() -> Result<()> {
    unsafe {
        let mut module = HMODULE::default();
        GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS|GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
        PCWSTR(DllRegisterServer as *const () as _), &mut module)?;
        let mut path = vec![0;32768];
        let n = GetModuleFileNameW(Some(module), &mut path) as usize;
        check(n>0 && n<path.len())?;
        let key = HSTRING::from(format!(r"Software\Classes\CLSID\{CLSID}\InprocServer32"));
        let mut h = HKEY::default();
        RegCreateKeyExW(HKEY_LOCAL_MACHINE, &key, None, None, REG_OPTION_NON_VOLATILE, KEY_WRITE, None, &mut h, None).ok()?;
        let bytes = |v: &[u16]| v.iter().flat_map(|i|i.to_le_bytes()).collect::<Vec<_>>();
        let result = RegSetValueExW(h, PCWSTR::null(), None, REG_SZ, Some(&bytes(&path[..=n]))).ok().and_then(|_|RegSetValueExW(h,
        w!("ThreadingModel"), None, REG_SZ, Some(&bytes(&[66, 111, 116, 104, 0]))).ok());
        let _ = RegCloseKey(h);
        result
    }
}

#[unsafe(no_mangle)] extern "system" fn DllRegisterServer() -> HRESULT {
    register().into()
}

#[unsafe(no_mangle)] extern "system" fn DllUnregisterServer() -> HRESULT {
    unsafe {
        let e = RegDeleteTreeW(HKEY_LOCAL_MACHINE, &HSTRING::from(format!(r"Software\Classes\CLSID\{CLSID}")));
        if e == ERROR_FILE_NOT_FOUND {
            S_OK
        } else {
            e.to_hresult()
        }
    }
}
