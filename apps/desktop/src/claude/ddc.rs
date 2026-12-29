//! Reads the card's EDID directly over I2C on the HDMI port. Read only.
//! Windows has no API for this, so each graphics driver is asked in its own way: NVAPI or Intel's IGCL.
use std::{ffi::c_void, mem::{size_of, transmute, zeroed}, ptr::null_mut};
use windows_sys::{Win32::{Foundation::HMODULE, System::LibraryLoader::*}, core::{PCSTR, PCWSTR}, w};

type P = *mut c_void;

/// 8-bit I2C address of the EDID.
const EDID: u8 = 0xA0;

pub enum Ddc { Nvidia(Nvidia), Intel(Intel) }

impl Ddc {
    /// `device`: GDI name of the display, for example \\.\DISPLAY3
    pub fn open(device: &[u16; 32]) -> Result<Ddc, String> {
        // A PC can have both. Only the driver that owns the card's display succeeds.
        let nvidia = match Nvidia::open(device) {
            Some(Ok(d)) => return Ok(Ddc::Nvidia(d)),
            other => other.and_then(Result::err),
        };
        match Intel::open(w!("ControlLib.dll")) {
            Some(Ok(d)) => Ok(Ddc::Intel(d)),
            Some(Err(e)) => Err(e),
            None => Err(nvidia.unwrap_or("NVIDIA or Intel graphics with an up-to-date driver is required".into())),
        }
    }

    pub fn read(&self, offset: u8, buf: &mut [u8]) -> bool {
        match self {
            Ddc::Nvidia(d) => d.read(offset, buf),
            Ddc::Intel(d) => d.read(offset, buf).is_ok(),
        }
    }
}

#[repr(C)]
struct I2c { version: u32, mask: u32, is_ddc: u8, addr: u8, reg: *const u8, reg_size: u32, data: *mut u8, size: u32, speed: u32, khz: u32, port: u8, port_set: u32 }

pub struct Nvidia { read: unsafe extern "C" fn(P, *mut I2c) -> i32, gpu: P, mask: u32 }
unsafe impl Send for Nvidia {}

impl Nvidia {
    /// None: this PC has no NVIDIA driver.
    fn open(device: &[u16; 32]) -> Option<Result<Nvidia, String>> {
        unsafe {
            let lib = LoadLibraryExW(w!("nvapi64.dll"), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            GetProcAddress(lib, c"nvapi_QueryInterface".as_ptr() as PCSTR).map(|q| Self::find(transmute::<_, P>(q), device))
        }
    }

    fn find(q: P, device: &[u16; 32]) -> Result<Nvidia, String> {
        unsafe {
            let q: unsafe extern "C" fn(u32) -> P = transmute(q);
            let get = |id: u32| { let p = q(id); if p.is_null() { Err(format!("NVAPI function is missing: {id:#x}")) } else { Ok(p) } };
            let init: unsafe extern "C" fn() -> i32 = transmute(get(0x0150_E828)?);
            let handle: unsafe extern "C" fn(*const u8, *mut P) -> i32 = transmute(get(0x35C2_9134)?);
            let output: unsafe extern "C" fn(P, *mut u32) -> i32 = transmute(get(0xD995_937E)?);
            let gpus: unsafe extern "C" fn(P, *mut P, *mut u32) -> i32 = transmute(get(0x34EF_9506)?); // GetPhysicalGPUsFromDisplay
            let read = transmute::<P, unsafe extern "C" fn(P, *mut I2c) -> i32>(get(0x2FDE_12C5)?);
            let name: Vec<u8> = device.iter().take_while(|&&c| c != 0).map(|&c| c as u8).chain([0]).collect();
            let (mut h, mut mask, mut list, mut n) = (null_mut(), 0, [null_mut(); 64], 0);
            if init() != 0 || handle(name.as_ptr(), &mut h) != 0 || output(h, &mut mask) != 0 || gpus(h, list.as_mut_ptr(), &mut n) != 0 || n == 0 {
                return Err("NVAPI does not recognise the card's display".into());
            }
            Ok(Nvidia { read, gpu: list[0], mask })
        }
    }

    fn read(&self, offset: u8, buf: &mut [u8]) -> bool {
        let mut i = I2c { version: size_of::<I2c>() as u32 | 3 << 16, mask: self.mask, is_ddc: 1, addr: EDID, reg: &offset, reg_size: 1,
            data: buf.as_mut_ptr(), size: buf.len() as u32, speed: 0xFFFF, khz: 0, port: 0, port_set: 0 };
        unsafe { (self.read)(self.gpu, &mut i) == 0 }
    }
}

/// `ctl_init_args_t` in Intel's igcl_api.h
#[repr(C)]
struct InitArgs { size: u32, version: u8, app_version: u32, flags: u32, supported_version: u32, app_id: [u32; 4] }

/// `ctl_i2c_access_args_t` in Intel's igcl_api.h
#[repr(C)]
struct I2cArgs { size: u32, version: u8, data_size: u32, address: u32, operation: u32, offset: u32, flags: u32, rad: u64, data: [u8; 128] }

const _: () = assert!(size_of::<InitArgs>() == 36 && size_of::<I2cArgs>() == 168);

const IGCL_VERSION: u32 = 1 << 16 | 1;
const OPERATION_READ: u32 = 1;
const ONE_BYTE_OFFSET: u32 = 1 << 1;

type Enumerate = unsafe extern "C" fn(P, *mut u32, *mut P) -> u32;

pub struct Intel { api: P, close: unsafe extern "C" fn(P) -> u32, access: unsafe extern "C" fn(P, *mut I2cArgs) -> u32, output: P, flags: u32 }
unsafe impl Send for Intel {}

impl Intel {
    /// None: this PC has no Intel graphics driver.
    fn open(library: PCWSTR) -> Option<Result<Intel, String>> {
        let lib = unsafe { LoadLibraryExW(library, null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
        (!lib.is_null()).then(|| Self::find(lib))
    }

    fn find(lib: HMODULE) -> Result<Intel, String> {
        unsafe {
            let get = |name: &std::ffi::CStr| GetProcAddress(lib, name.as_ptr() as PCSTR).ok_or("The Intel graphics driver is too old");
            let init: unsafe extern "C" fn(*mut InitArgs, *mut P) -> u32 = transmute(get(c"ctlInit")?);
            let devices: Enumerate = transmute(get(c"ctlEnumerateDevices")?);
            let outputs: Enumerate = transmute(get(c"ctlEnumerateDisplayOutputs")?);
            let (close, access) = (transmute(get(c"ctlClose")?), transmute(get(c"ctlI2CAccess")?));

            let mut args: InitArgs = zeroed();
            (args.size, args.app_version) = (size_of::<InitArgs>() as u32, IGCL_VERSION);
            let mut api = null_mut();
            let e = init(&mut args, &mut api);
            if e != 0 { return Err(format!("Could not start the Intel graphics driver's control library: {e:#x}")); }

            let mut d = Intel { api, close, access, output: null_mut(), flags: 0 };
            let mut last = 0;
            for device in list(devices, api) {
                for output in list(outputs, device) {
                    // Without the flag the driver picks the offset size itself; older drivers do not know the flag
                    for flags in [ONE_BYTE_OFFSET, 0] {
                        (d.output, d.flags) = (output, flags);
                        // The display's name is in the second half of the first EDID block, which is never modified
                        let mut name = [0; 64];
                        match d.read(0x40, &mut name) {
                            Ok(()) if name.windows(12).any(|w| w.eq_ignore_ascii_case(b"MACROSILICON")) => return Ok(d),
                            Ok(()) => {}
                            Err(e) => last = e,
                        }
                    }
                }
            }
            Err(format!("The Intel graphics driver could not read the card's display: {last:#x}"))
        }
    }

    /// The error is the driver's own code.
    fn read(&self, offset: u8, buf: &mut [u8]) -> Result<(), u32> {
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
