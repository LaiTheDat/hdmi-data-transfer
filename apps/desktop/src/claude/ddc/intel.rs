//! Intel: the Graphics Control Library (IGCL) that comes with the driver for 12th generation Core and newer.
//! https://github.com/intel/drivers.gpu.control-library
use super::{EDID, Library, Opened, P, Reader, is_card};
use std::{mem::{size_of, transmute, zeroed}, ptr::null_mut};

/// `ctl_init_args_t`
#[repr(C)]
struct InitArgs { size: u32, version: u8, app_version: u32, flags: u32, supported_version: u32, app_id: [u32; 4] }

/// `ctl_i2c_access_args_t`
#[repr(C)]
struct I2cArgs { size: u32, version: u8, data_size: u32, address: u32, operation: u32, offset: u32, flags: u32, rad: u64, data: [u8; 128] }

const _: () = assert!(size_of::<InitArgs>() == 36 && size_of::<I2cArgs>() == 168);

const VERSION: u32 = 1 << 16 | 1;
const OPERATION_READ: u32 = 1;
const ONE_BYTE_OFFSET: u32 = 1 << 1;

type Init = unsafe extern "C" fn(*mut InitArgs, *mut P) -> i32;
type Enumerate = unsafe extern "C" fn(P, *mut u32, *mut P) -> i32;
type Access = unsafe extern "C" fn(P, *mut I2cArgs) -> i32;
type Close = unsafe extern "C" fn(P) -> i32;

struct Intel { api: P, close: Close, access: Access, output: P, flags: u32 }
unsafe impl Send for Intel {}

pub fn open(lib: &Library, _: &[u16; 32]) -> Opened {
    unsafe {
        let init: Init = transmute(lib.get(c"ctlInit")?);
        let devices: Enumerate = transmute(lib.get(c"ctlEnumerateDevices")?);
        let outputs: Enumerate = transmute(lib.get(c"ctlEnumerateDisplayOutputs")?);
        let close: Close = transmute(lib.get(c"ctlClose")?);
        let access: Access = transmute(lib.get(c"ctlI2CAccess")?);

        let mut args: InitArgs = zeroed();
        (args.size, args.app_version) = (size_of::<InitArgs>() as u32, VERSION);
        let mut api = null_mut();
        let e = init(&mut args, &mut api);
        if e != 0 { return Err(format!("Could not start the graphics driver's control library: {e:#x}")); }

        let mut d = Intel { api, close, access, output: null_mut(), flags: 0 };
        let mut last = 0;
        for device in list(devices, api) {
            for output in list(outputs, device) {
                // Without the flag the driver picks the offset size itself; older drivers do not know the flag
                for flags in [ONE_BYTE_OFFSET, 0] {
                    (d.output, d.flags) = (output, flags);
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

impl Reader for Intel {
    fn read(&self, offset: u8, buf: &mut [u8]) -> Result<(), i32> {
        let mut a = I2cArgs { size: size_of::<I2cArgs>() as u32, version: 0, data_size: buf.len() as u32, address: EDID as u32,
            operation: OPERATION_READ, offset: offset as u32, flags: self.flags, rad: 0, data: [0; 128] };
        match unsafe { (self.access)(self.output, &mut a) } {
            0 => { buf.copy_from_slice(&a.data[..buf.len()]); Ok(()) }
            e => Err(e),
        }
    }
}

impl Drop for Intel {
    fn drop(&mut self) { unsafe { (self.close)(self.api); } }
}

/// IGCL lists: ask for the count, then for that many handles.
unsafe fn list(f: Enumerate, parent: P) -> Vec<P> {
    unsafe {
        let mut n = 0;
        if f(parent, &mut n, null_mut()) != 0 { return vec![]; }
        let mut v = vec![null_mut(); n as usize];
        if n == 0 || f(parent, &mut n, v.as_mut_ptr()) != 0 { return vec![]; }
        v.truncate(n as usize);
        v
    }
}

#[cfg(test)]
mod tests {
    use super::{*, super::tests::{answer, check}};
    use std::ffi::CStr;

    const API: P = 0x11 as P;
    const DEVICE: P = 0x21 as P;
    const OUTPUTS: usize = 0x31;

    unsafe extern "C" fn init(a: *mut InitArgs, api: *mut P) -> i32 {
        unsafe { if (*a).size != 36 || (*a).app_version != 0x10001 { return 1; } *api = API; }
        0
    }
    unsafe extern "C" fn close(api: P) -> i32 { assert_eq!(api, API); 0 }
    unsafe extern "C" fn devices(api: P, n: *mut u32, to: *mut P) -> i32 {
        assert_eq!(api, API);
        unsafe { *n = 1; if !to.is_null() { *to = DEVICE; } }
        0
    }
    unsafe extern "C" fn outputs(device: P, n: *mut u32, to: *mut P) -> i32 {
        assert_eq!(device, DEVICE);
        unsafe { *n = 3; if !to.is_null() { for i in 0..3 { *to.add(i) = (OUTPUTS + i) as P; } } }
        0
    }
    unsafe extern "C" fn access(output: P, a: *mut I2cArgs) -> i32 {
        let a = unsafe { &mut *a };
        if a.size != 168 || a.address != 0xA0 || a.operation != 1 || a.data_size > 128 || a.flags != ONE_BYTE_OFFSET { return 2; }
        !unsafe { answer(output as usize - OUTPUTS, a.offset as usize, a.data.as_mut_ptr(), a.data_size as usize) } as i32
    }
    /// A driver from before the offset size flags.
    unsafe extern "C" fn old_access(output: P, a: *mut I2cArgs) -> i32 {
        unsafe {
            if (*a).flags != 0 { return 3; }
            (*a).flags = ONE_BYTE_OFFSET;
            access(output, a)
        }
    }
    unsafe extern "C" fn broken_access(_: P, _: *mut I2cArgs) -> i32 { 0x4000_000B }

    fn open_with(access: Access) -> Opened {
        open(&Library(&|name: &CStr| match name.to_str().unwrap() {
            "ctlInit" => init as Init as P,
            "ctlClose" => close as Close as P,
            "ctlEnumerateDevices" => devices as Enumerate as P,
            "ctlEnumerateDisplayOutputs" => outputs as Enumerate as P,
            "ctlI2CAccess" => access as P,
            _ => null_mut(),
        }), &[0; 32])
    }

    #[test]
    fn finds_the_card() {
        check(open_with(access));
        check(open_with(old_access));
    }

    #[test]
    fn reports_the_driver_error() {
        assert!(open_with(broken_access).err().unwrap().ends_with(": 0x4000000b"));
    }
}
