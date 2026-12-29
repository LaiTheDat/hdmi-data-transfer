//! AMD: the Display Library (ADL) that comes with every Radeon and Ryzen graphics driver.
//! https://github.com/GPUOpen-LibrariesAndSDKs/display-library
use super::{EDID, Library, Opened, P, Reader, is_card};
use std::{mem::{size_of, transmute}, ptr::null_mut};
use windows_sys::Win32::{Foundation::LocalFree, System::Memory::{LPTR, LocalAlloc}};

/// `ADLDisplayInfo`
#[repr(C)]
#[derive(Clone, Copy)]
struct DisplayInfo { logical: i32, physical: i32, logical_adapter: i32, physical_adapter: i32, controller: i32, name: [u8; 256], manufacturer: [u8; 256],
    kind: i32, output_type: i32, connector: i32, mask: i32, value: i32 }

const _: () = assert!(size_of::<DisplayInfo>() == 552);

/// Set in `DisplayInfo::value`
const CONNECTED: i32 = 1;
/// `ADL_DDC_OPTION_COMBOWRITEREAD`
const WRITE_THEN_READ: i32 = 0x10;

type Alloc = unsafe extern "system" fn(i32) -> P;
type Create = unsafe extern "C" fn(Alloc, i32, *mut P) -> i32;
type Destroy = unsafe extern "C" fn(P) -> i32;
type Count = unsafe extern "C" fn(P, *mut i32) -> i32;
type Displays = unsafe extern "C" fn(P, i32, *mut i32, *mut *mut DisplayInfo, i32) -> i32;
type Access = unsafe extern "C" fn(P, i32, i32, i32, i32, i32, *const u8, *mut i32, *mut u8) -> i32;

struct Amd { api: P, destroy: Destroy, access: Access, adapter: i32, display: i32, option: i32 }
unsafe impl Send for Amd {}

unsafe extern "system" fn alloc(size: i32) -> P { unsafe { LocalAlloc(LPTR, size as usize) } }

pub fn open(lib: &Library, _: &[u16; 32]) -> Opened {
    unsafe {
        let create: Create = transmute(lib.get(c"ADL2_Main_Control_Create")?);
        let destroy: Destroy = transmute(lib.get(c"ADL2_Main_Control_Destroy")?);
        let count: Count = transmute(lib.get(c"ADL2_Adapter_NumberOfAdapters_Get")?);
        let displays: Displays = transmute(lib.get(c"ADL2_Display_DisplayInfo_Get")?);
        let access: Access = transmute(lib.get(c"ADL2_Display_DDCBlockAccess_Get")?);

        let mut api = null_mut();
        let e = create(alloc, 1, &mut api); // 1 = only adapters that are present
        if e < 0 { return Err(format!("Could not start the graphics driver's control library: {e:#x}")); }

        let mut d = Amd { api, destroy, access, adapter: 0, display: 0, option: 0 };
        let (mut adapters, mut last) = (0, 0);
        count(api, &mut adapters);
        for adapter in 0..adapters {
            let (mut n, mut found) = (0, null_mut::<DisplayInfo>());
            let e = displays(api, adapter, &mut n, &mut found, 0);
            if found.is_null() { if e < 0 { last = e; } continue; }
            let connected: Vec<i32> = if e < 0 { vec![] } else {
                std::slice::from_raw_parts(found, n.max(0) as usize).iter().filter(|i| i.value & CONNECTED != 0).map(|i| i.logical).collect()
            };
            LocalFree(found as P);
            for display in connected {
                for option in [0, WRITE_THEN_READ] {
                    (d.adapter, d.display, d.option) = (adapter, display, option);
                    match is_card(&d) {
                        Ok(true) => return Ok(Box::new(d)),
                        Ok(false) => {}
                        Err(e) => last = e,
                    }
                }
            }
        }
        Err(format!("The graphics driver could not read the card's display: {last:#x}"))
    }
}

impl Reader for Amd {
    fn read(&self, offset: u8, buf: &mut [u8]) -> Result<(), i32> {
        let send = [EDID, offset];
        // A buffer of our own, in case a driver returns more than it was asked for
        let (mut size, mut data) = (buf.len() as i32, [0u8; 256]);
        match unsafe { (self.access)(self.api, self.adapter, self.display, self.option, 0, send.len() as i32, send.as_ptr(), &mut size, data.as_mut_ptr()) } {
            e if e < 0 => Err(e),
            _ => { buf.copy_from_slice(&data[..buf.len()]); Ok(()) }
        }
    }
}

impl Drop for Amd {
    fn drop(&mut self) { unsafe { (self.destroy)(self.api); } }
}

#[cfg(test)]
mod tests {
    use super::{*, super::tests::{answer, check}};
    use std::ffi::CStr;

    const API: P = 0x11 as P;

    unsafe extern "C" fn create(_: Alloc, _: i32, api: *mut P) -> i32 { unsafe { *api = API; } 0 }
    unsafe extern "C" fn destroy(api: P) -> i32 { assert_eq!(api, API); 0 }
    unsafe extern "C" fn count(_: P, n: *mut i32) -> i32 { unsafe { *n = 2; } 0 }
    /// Adapter 0 cannot list its displays; adapter 1 has three, with logical indexes 5 to 7.
    unsafe extern "C" fn displays(api: P, adapter: i32, n: *mut i32, to: *mut *mut DisplayInfo, _: i32) -> i32 {
        assert_eq!(api, API);
        if adapter == 0 { return -1; }
        unsafe {
            *n = 3;
            *to = alloc(3 * size_of::<DisplayInfo>() as i32) as *mut DisplayInfo;
            for i in 0..3 { ((*(*to).add(i)).logical, (*(*to).add(i)).value) = (5 + i as i32, (i > 0) as i32); }
        }
        0
    }
    unsafe extern "C" fn access(api: P, adapter: i32, display: i32, option: i32, _: i32, sent: i32, send: *const u8, size: *mut i32, to: *mut u8) -> i32 {
        assert!(api == API && adapter == 1 && display > 5, "asked a display that is not connected");
        unsafe {
            if option != 0 || sent != 2 || *send != 0xA0 { return -3; }
            if answer(display as usize - 5, *send.add(1) as usize, to, *size as usize) { 0 } else { -1 }
        }
    }
    /// A driver that only answers the combined command.
    unsafe extern "C" fn combined_access(api: P, adapter: i32, display: i32, option: i32, c: i32, sent: i32, send: *const u8, size: *mut i32, to: *mut u8) -> i32 {
        if option != WRITE_THEN_READ { return -3; }
        unsafe { access(api, adapter, display, 0, c, sent, send, size, to) }
    }
    unsafe extern "C" fn broken_access(_: P, _: i32, _: i32, _: i32, _: i32, _: i32, _: *const u8, _: *mut i32, _: *mut u8) -> i32 { -8 }

    fn open_with(access: Access) -> Opened {
        open(&Library(&|name: &CStr| match name.to_str().unwrap() {
            "ADL2_Main_Control_Create" => create as Create as P,
            "ADL2_Main_Control_Destroy" => destroy as Destroy as P,
            "ADL2_Adapter_NumberOfAdapters_Get" => count as Count as P,
            "ADL2_Display_DisplayInfo_Get" => displays as Displays as P,
            "ADL2_Display_DDCBlockAccess_Get" => access as P,
            _ => null_mut(),
        }), &[0; 32])
    }

    #[test]
    fn finds_the_card() {
        check(open_with(access));
        check(open_with(combined_access));
    }

    #[test]
    fn reports_the_driver_error() {
        assert!(open_with(broken_access).err().unwrap().ends_with(": 0xfffffff8"));
    }
}
