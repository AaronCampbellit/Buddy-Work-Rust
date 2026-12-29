// Forward the full IMFAttributes interface to the system attribute store.
use super::*;
impl IMFAttributes_Impl for Activation_Impl {
    fn GetItem(&self, guidkey: *const GUID, pvalue: *mut PROPVARIANT) -> Result<()> {
        unsafe {
            (Interface::vtable(&self.attrs).GetItem)(self.attrs.as_raw(), guidkey, pvalue).ok()
        }
    }
    fn GetItemType(&self, guidkey: *const GUID) -> Result<MF_ATTRIBUTE_TYPE> {
        unsafe {
            let mut val = Default::default();
            (Interface::vtable(&self.attrs).GetItemType)(self.attrs.as_raw(), guidkey, &mut val).ok()?;
            Ok(val)
        }
    }
    fn CompareItem(&self, guidkey: *const GUID, value: *const PROPVARIANT) -> Result<BOOL> {
        unsafe {
            let mut val = Default::default();
            (Interface::vtable(&self.attrs).CompareItem)(self.attrs.as_raw(), guidkey, value, &mut val).ok()?;
            Ok(val)
        }
    }
    fn Compare(&self, ptheirs: Ref<IMFAttributes>, matchtype: MF_ATTRIBUTES_MATCH_TYPE) -> Result<BOOL> {
        unsafe {
            let mut val = Default::default();
            (Interface::vtable(&self.attrs).Compare)(self.attrs.as_raw(), ptheirs.as_ref().map_or(std::ptr::null_mut(),
            Interface::as_raw), matchtype, &mut val).ok()?;
            Ok(val)
        }
    }
    fn GetUINT32(&self, guidkey: *const GUID) -> Result<u32> {
        unsafe {
            let mut val = Default::default();
            (Interface::vtable(&self.attrs).GetUINT32)(self.attrs.as_raw(), guidkey, &mut val).ok()?;
            Ok(val)
        }
    }
    fn GetUINT64(&self, guidkey: *const GUID) -> Result<u64> {
        unsafe {
            let mut val = Default::default();
            (Interface::vtable(&self.attrs).GetUINT64)(self.attrs.as_raw(), guidkey, &mut val).ok()?;
            Ok(val)
        }
    }
    fn GetDouble(&self, guidkey: *const GUID) -> Result<f64> {
        unsafe {
            let mut val = Default::default();
            (Interface::vtable(&self.attrs).GetDouble)(self.attrs.as_raw(), guidkey, &mut val).ok()?;
            Ok(val)
        }
    }
    fn GetGUID(&self, guidkey: *const GUID) -> Result<GUID> {
        unsafe {
            let mut val = Default::default();
            (Interface::vtable(&self.attrs).GetGUID)(self.attrs.as_raw(), guidkey, &mut val).ok()?;
            Ok(val)
        }
    }
    fn GetStringLength(&self, guidkey: *const GUID) -> Result<u32> {
        unsafe {
            let mut val = Default::default();
            (Interface::vtable(&self.attrs).GetStringLength)(self.attrs.as_raw(), guidkey, &mut val).ok()?;
            Ok(val)
        }
    }
    fn GetString(&self, guidkey: *const GUID, pwszvalue: PWSTR, cchbufsize: u32, pcchlength: *mut u32) -> Result<()> {
        unsafe {
            (Interface::vtable(&self.attrs).GetString)(self.attrs.as_raw(), guidkey, pwszvalue, cchbufsize, pcchlength).ok()
        }
    }
    fn GetAllocatedString(&self, guidkey: *const GUID, ppwszvalue: *mut PWSTR, pcchlength: *mut u32) -> Result<()> {
        unsafe {
            (Interface::vtable(&self.attrs).GetAllocatedString)(self.attrs.as_raw(), guidkey, ppwszvalue, pcchlength).ok()
        }
    }
    fn GetBlobSize(&self, guidkey: *const GUID) -> Result<u32> {
        unsafe {
            let mut val = Default::default();
            (Interface::vtable(&self.attrs).GetBlobSize)(self.attrs.as_raw(), guidkey, &mut val).ok()?;
            Ok(val)
        }
    }
    fn GetBlob(&self, guidkey: *const GUID, pbuf: *mut u8, cbbufsize: u32, pcbblobsize: *mut u32) -> Result<()> {
        unsafe {
            (Interface::vtable(&self.attrs).GetBlob)(self.attrs.as_raw(), guidkey, pbuf, cbbufsize, pcbblobsize).ok()
        }
    }
    fn GetAllocatedBlob(&self, guidkey: *const GUID, ppbuf: *mut *mut u8, pcbsize: *mut u32) -> Result<()> {
        unsafe {
            (Interface::vtable(&self.attrs).GetAllocatedBlob)(self.attrs.as_raw(), guidkey, ppbuf, pcbsize).ok()
        }
    }
    fn GetUnknown(&self, guidkey: *const GUID, riid: *const GUID, ppv: *mut *mut c_void) -> Result<()> {
        unsafe {
            (Interface::vtable(&self.attrs).GetUnknown)(self.attrs.as_raw(), guidkey, riid, ppv).ok()
        }
    }
    fn SetItem(&self, guidkey: *const GUID, value: *const PROPVARIANT) -> Result<()> {
        unsafe {
            (Interface::vtable(&self.attrs).SetItem)(self.attrs.as_raw(), guidkey, value).ok()
        }
    }
    fn DeleteItem(&self, guidkey: *const GUID) -> Result<()> {
        unsafe {
            (Interface::vtable(&self.attrs).DeleteItem)(self.attrs.as_raw(), guidkey).ok()
        }
    }
    fn DeleteAllItems(&self) -> Result<()> {
        unsafe {
            (Interface::vtable(&self.attrs).DeleteAllItems)(self.attrs.as_raw()).ok()
        }
    }
    fn SetUINT32(&self, guidkey: *const GUID, unvalue: u32) -> Result<()> {
        unsafe {
            (Interface::vtable(&self.attrs).SetUINT32)(self.attrs.as_raw(), guidkey, unvalue).ok()
        }
    }
    fn SetUINT64(&self, guidkey: *const GUID, unvalue: u64) -> Result<()> {
        unsafe {
            (Interface::vtable(&self.attrs).SetUINT64)(self.attrs.as_raw(), guidkey, unvalue).ok()
        }
    }
    fn SetDouble(&self, guidkey: *const GUID, fvalue: f64) -> Result<()> {
        unsafe {
            (Interface::vtable(&self.attrs).SetDouble)(self.attrs.as_raw(), guidkey, fvalue).ok()
        }
    }
    fn SetGUID(&self, guidkey: *const GUID, guidvalue: *const GUID) -> Result<()> {
        unsafe {
            (Interface::vtable(&self.attrs).SetGUID)(self.attrs.as_raw(), guidkey, guidvalue).ok()
        }
    }
    fn SetString(&self, guidkey: *const GUID, wszvalue: &PCWSTR) -> Result<()> {
        unsafe {
            (Interface::vtable(&self.attrs).SetString)(self.attrs.as_raw(), guidkey, *wszvalue).ok()
        }
    }
    fn SetBlob(&self, guidkey: *const GUID, pbuf: *const u8, cbbufsize: u32) -> Result<()> {
        unsafe {
            (Interface::vtable(&self.attrs).SetBlob)(self.attrs.as_raw(), guidkey, pbuf, cbbufsize).ok()
        }
    }
    fn SetUnknown(&self, guidkey: *const GUID, punknown: Ref<IUnknown>) -> Result<()> {
        unsafe {
            (Interface::vtable(&self.attrs).SetUnknown)(self.attrs.as_raw(), guidkey, punknown.as_ref().map_or(std::ptr::null_mut(),
            Interface::as_raw)).ok()
        }
    }
    fn LockStore(&self) -> Result<()> {
        unsafe {
            (Interface::vtable(&self.attrs).LockStore)(self.attrs.as_raw()).ok()
        }
    }
    fn UnlockStore(&self) -> Result<()> {
        unsafe {
            (Interface::vtable(&self.attrs).UnlockStore)(self.attrs.as_raw()).ok()
        }
    }
    fn GetCount(&self) -> Result<u32> {
        unsafe {
            let mut val = Default::default();
            (Interface::vtable(&self.attrs).GetCount)(self.attrs.as_raw(), &mut val).ok()?;
            Ok(val)
        }
    }
    fn GetItemByIndex(&self, unindex: u32, pguidkey: *mut GUID, pvalue: *mut PROPVARIANT) -> Result<()> {
        unsafe {
            (Interface::vtable(&self.attrs).GetItemByIndex)(self.attrs.as_raw(), unindex, pguidkey, pvalue).ok()
        }
    }
    fn CopyAllItems(&self, pdest: Ref<IMFAttributes>) -> Result<()> {
        unsafe {
            (Interface::vtable(&self.attrs).CopyAllItems)(self.attrs.as_raw(), pdest.as_ref().map_or(std::ptr::null_mut(),
            Interface::as_raw)).ok()
        }
    }
}
