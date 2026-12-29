//! Minimal dynamic bindings to the pinned ONNX Runtime 1.31 C ABI.
//! The DLL remains loaded for the process lifetime. Only the AI paths call this module.
use windows::{core::*, Win32::{Foundation::*, System::LibraryLoader::*}};
use crate::{common::*, pixels::*};
use std::{ffi::{c_char, c_void, CStr, CString}, ptr::{null, null_mut}, sync::OnceLock, os::windows::ffi::OsStrExt};

type P = *mut c_void;
#[derive(Clone, Copy)]
struct Api(*const *const c_void);
struct Obj(Api, P, usize);
impl Drop for Obj {
    fn drop(&mut self) {
        unsafe {
            let release: unsafe extern "system" fn(P) = std::mem::transmute(*self.0.0.add(self.2));
            release(self.1)
        }
    }
}

// The slot numbers are offsets in OrtApi from onnxruntime_c_api.h version 31.
// Every entry except error accessors and releases returns an owned OrtStatus* or null.
macro_rules! call {
    ($api: expr, $slot: literal, $($ty: ty => $v: expr), +) => {
        {
            let f: unsafe extern "system" fn($($ty), +) -> P = std::mem::transmute(*$api.0.add($slot));
            let e = f($($v), +);
            if !e.is_null() {
                let status = Obj($api, e, 93);
                let text: unsafe extern "system" fn(P) -> *const c_char = std::mem::transmute(*$api.0.add(2));
                return fail(&CStr::from_ptr(text(status.1)).to_string_lossy())
            }
        }
    };
}

pub struct Model {
    session: Obj, memory: Obj, _env: Obj, input: CString, output: CString
}

// Each session is only used through &mut Model and can move between MTA threads.
unsafe impl Send for Model {
}

impl Model {
    pub fn new() -> Result<Self> {
        unsafe {
            let dir = std::env::current_exe().map_err(|_|E_FAIL)?.parent().ok_or(E_FAIL)?.join("ai");
            static TABLE: OnceLock<Result<usize> >= OnceLock::new();
            let addr = TABLE.get_or_init( || {
                let module = LoadLibraryExW(&HSTRING::from(dir.join("onnxruntime.dll").as_os_str()), None, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR|LOAD_LIBRARY_SEARCH_SYSTEM32)?;
                type GetApi = unsafe extern "system" fn(u32) -> *const *const c_void;
                let base: unsafe extern "system" fn() -> *const GetApi = std::mem::transmute(GetProcAddress(module, s!("OrtGetApiBase")).ok_or(E_FAIL)?);
                let table = (*base())(31);
                if table.is_null() {
                    return fail("ONNX Runtime 1.31 required")
                }
                Ok(table as usize)
            }).clone()?;
            let api = Api(addr as _);
            let mut out = null_mut();
            call!(api, 3, i32 => 2, *const c_char => c"BuddyCamera".as_ptr(), *mut P => &mut out);
            let env = Obj(api, out, 92);
            call!(api, 6, P => env.1);
            call!(api, 10, *mut P => &mut out);
            let options = Obj(api, out, 100);
            call!(api, 23, P => options.1, i32 => 99);
            // Small PPHumanSeg operators hand off work frequently. Bound both
            // CPU parallelism and the time spent polling between operators.
            let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(4)) as i32;
            call!(api, 24, P => options.1, i32 => threads);
            call!(api, 25, P => options.1, i32 => 1);
            call!(api, 130, P => options.1, *const c_char => c"session.intra_op.allow_spinning".as_ptr(), *const c_char => c"1".as_ptr());
            call!(api, 130, P => options.1, *const c_char => c"session.intra_op.spin_duration_us".as_ptr(), *const c_char => c"300".as_ptr());
            call!(api, 130, P => options.1, *const c_char => c"session.intra_op.spin_backoff_max".as_ptr(), *const c_char => c"8".as_ptr());
            let path: Vec<_ >= dir.join("person-segmentation.onnx").as_os_str().encode_wide().chain([0]).collect();
            call!(api, 7, P => env.1, *const u16 => path.as_ptr(), P => options.1, *mut P => &mut out);
            let session = Obj(api, out, 95);
            call!(api, 69, i32 => 1, i32 => 0, *mut P => &mut out);
            let memory = Obj(api, out, 94);
            let mut alloc = null_mut();
            call!(api, 78, *mut P => &mut alloc);
            let mut name = std::ptr::null_mut::<c_char>();
            call!(api, 36, P => session.1, usize => 0, P => alloc, *mut *mut c_char => &mut name);
            let input = CStr::from_ptr(name).to_owned();
            call!(api, 76, P => alloc, P => name.cast());
            call!(api, 37, P => session.1, usize => 0, P => alloc, *mut *mut c_char => &mut name);
            let output = CStr::from_ptr(name).to_owned();
            call!(api, 76, P => alloc, P => name.cast());
            let mut model = Self {
                session, memory, _env: env, input, output
            };
            model.infer(&mut vec![0.;N*3])?;
            Ok(model)
        }
    }
    fn infer(&mut self, input: &mut [f32]) -> Result<Vec<f32>> {
        unsafe {
            check(input.len() == 3*N)?;
            let shape = [1i64, 3, 192, 192];
            let api = self.session.0;
            let mut ptr = null_mut();
            call!(api, 49, P => self.memory.1, P => input.as_mut_ptr().cast(), usize => std::mem::size_of_val(input), *const i64 => shape.as_ptr(),
            usize => 4, i32 => 1, *mut P => &mut ptr);
            let tensor = Obj(api, ptr, 96);
            let mut value = null_mut();
            call!(api, 9, P => self.session.1, *const c_void => null(), *const *const c_char => &self.input.as_ptr(), *const P => &tensor.1,
            usize => 1, *const *const c_char => &self.output.as_ptr(), usize => 1, *mut P => &mut value);
            let result = Obj(api, value, 96);
            call!(api, 65, P => result.1, *mut P => &mut ptr);
            let info = Obj(api, ptr, 99);
            let mut elem = 0;
            let mut rank = 0;
            call!(api, 60, P => info.1, *mut i32 => &mut elem);
            call!(api, 61, P => info.1, *mut usize => &mut rank);
            check(elem == 1 && rank == 4)?;
            let mut dims = [0i64;4];
            call!(api, 62, P => info.1, *mut i64 => dims.as_mut_ptr(), usize => 4);
            check(dims == [1, 2, 192, 192])?;
            call!(api, 51, P => result.1, *mut P => &mut ptr);
            check(!ptr.is_null())?;
            let mask = std::slice::from_raw_parts(ptr.cast::<f32>().add(N), N);
            check(mask.iter().all(|v|(0.0..=1.0).contains(v)))?;
            Ok(mask.to_vec())
        }
    }
    pub fn mask(&mut self, f: &[u8], m: Mode) -> Result<(Vec<f32>, Vec<f32>)> {
        let mut input = vec![0.;3*N];
        let mut guide = vec![0.;N];
        prepare(f, m, &mut input, &mut guide);
        Ok((self.infer(&mut input)?, guide))
    }
}
