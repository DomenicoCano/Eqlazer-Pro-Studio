use std::ffi::{c_char, c_void};

pub const VST_MAGIC: i32 = 0x5673_7450; // 'VstP'
pub const EFF_FLAGS_CAN_REPLACING: i32 = 1 << 4;
pub const EFF_FLAGS_CAN_DOUBLE_REPLACING: i32 = 1 << 12;

pub const EFF_OPEN: i32 = 0;
pub const EFF_CLOSE: i32 = 1;
pub const EFF_SET_PROGRAM: i32 = 2;
pub const EFF_GET_PROGRAM: i32 = 3;
pub const EFF_GET_PROGRAM_NAME: i32 = 5;
pub const EFF_SET_SAMPLE_RATE: i32 = 10;
pub const EFF_SET_BLOCK_SIZE: i32 = 11;
pub const EFF_MAINS_CHANGED: i32 = 12;
pub const EFF_GET_EFFECT_NAME: i32 = 45;
pub const EFF_GET_VENDOR_STRING: i32 = 47;
pub const EFF_GET_PRODUCT_STRING: i32 = 48;
pub const EFF_GET_VENDOR_VERSION: i32 = 49;
pub const EFF_CAN_DO: i32 = 51;
pub const EFF_GET_TAIL_SIZE: i32 = 52;
pub const EFF_GET_VST_VERSION: i32 = 58;
pub const EFF_GET_PLUG_CATEGORY: i32 = 35;

pub type HostCallbackProc = extern "C" fn(
    effect: *mut AEffect,
    opcode: i32,
    index: i32,
    value: isize,
    ptr: *mut c_void,
    opt: f32,
) -> isize;

pub type DispatcherProc = extern "C" fn(
    effect: *mut AEffect,
    opcode: i32,
    index: i32,
    value: isize,
    ptr: *mut c_void,
    opt: f32,
) -> isize;

pub type ProcessProc = extern "C" fn(
    effect: *mut AEffect,
    inputs: *mut *mut f32,
    outputs: *mut *mut f32,
    sample_frames: i32,
);

pub type ProcessDoubleProc = extern "C" fn(
    effect: *mut AEffect,
    inputs: *mut *mut f64,
    outputs: *mut *mut f64,
    sample_frames: i32,
);

pub type SetParameterProc = extern "C" fn(effect: *mut AEffect, index: i32, parameter: f32);
pub type GetParameterProc = extern "C" fn(effect: *mut AEffect, index: i32) -> f32;

#[repr(C)]
pub struct AEffect {
    pub magic: i32,
    pub dispatcher: DispatcherProc,
    pub process: ProcessProc,
    pub set_parameter: SetParameterProc,
    pub get_parameter: GetParameterProc,
    pub num_programs: i32,
    pub num_params: i32,
    pub num_inputs: i32,
    pub num_outputs: i32,
    pub flags: i32,
    pub resvd1: isize,
    pub resvd2: isize,
    pub initial_delay: i32,
    pub real_qualities: i32,
    pub off_qualities: i32,
    pub io_ratio: f32,
    pub object: *mut c_void,
    pub user: *mut c_void,
    pub unique_id: i32,
    pub version: i32,
    pub process_replacing: ProcessProc,
    pub process_double_replacing: ProcessDoubleProc,
    pub future: [u8; 56],
}

pub unsafe fn write_c_str(ptr: *mut c_void, text: &str, max_len: usize) {
    if ptr.is_null() || max_len == 0 {
        return;
    }
    let dst = ptr as *mut c_char;
    let bytes = text.as_bytes();
    let count = bytes.len().min(max_len - 1);
    for (i, &b) in bytes.iter().take(count).enumerate() {
        *dst.add(i) = b as c_char;
    }
    *dst.add(count) = 0;
}
