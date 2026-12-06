pub mod dsp;
pub mod mic_dsp;
pub mod vst2_abi;

use crate::dsp::MasteringEngine;
use crate::vst2_abi::*;
use eqlazer_common::shm::ShmHandle;
use std::ffi::{c_char, c_void, CStr};
use std::panic::catch_unwind;
use std::sync::atomic::Ordering;

struct PluginInstance {
    effect: AEffect,
    engine: MasteringEngine,
    shm: Option<ShmHandle>,
    #[allow(dead_code)]
    host_callback: HostCallbackProc,
    // Small scratch buffer for double-precision host fallback
    scratch_in_l: Vec<f32>,
    scratch_in_r: Vec<f32>,
    scratch_out_l: Vec<f32>,
    scratch_out_r: Vec<f32>,
}

impl PluginInstance {
    fn new(host_callback: HostCallbackProc) -> Self {
        let shm = ShmHandle::open_or_create(true).ok();
        let mut engine = MasteringEngine::new(48000.0);
        if let Some(ref handle) = shm {
            engine.apply_params(handle.layout().read_params());
        }
        Self {
            effect: AEffect {
                magic: VST_MAGIC,
                dispatcher: dispatcher_cb,
                process: process_replacing_cb,
                set_parameter: set_parameter_cb,
                get_parameter: get_parameter_cb,
                num_programs: 1,
                num_params: 6,
                num_inputs: 2,
                num_outputs: 2,
                flags: EFF_FLAGS_CAN_REPLACING | EFF_FLAGS_CAN_DOUBLE_REPLACING,
                resvd1: 0,
                resvd2: 0,
                initial_delay: 72,
                real_qualities: 0,
                off_qualities: 0,
                io_ratio: 1.0,
                object: std::ptr::null_mut(),
                user: std::ptr::null_mut(),
                unique_id: 0x4551_4C5A, // 'EQLZ'
                version: 1000,
                process_replacing: process_replacing_cb,
                process_double_replacing: process_double_replacing_cb,
                future: [0; 56],
            },
            engine,
            shm,
            host_callback,
            scratch_in_l: vec![0.0; 4096],
            scratch_in_r: vec![0.0; 4096],
            scratch_out_l: vec![0.0; 4096],
            scratch_out_r: vec![0.0; 4096],
        }
    }
}

#[inline(always)]
unsafe fn instance_from_effect<'a>(effect: *mut AEffect) -> Option<&'a mut PluginInstance> {
    if effect.is_null() {
        return None;
    }
    let ptr = (*effect).object as *mut PluginInstance;
    if ptr.is_null() {
        None
    } else {
        Some(&mut *ptr)
    }
}

extern "C" fn dispatcher_cb(
    effect: *mut AEffect,
    opcode: i32,
    index: i32,
    value: isize,
    ptr: *mut c_void,
    opt: f32,
) -> isize {
    catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        match opcode {
            EFF_OPEN => 0,
            EFF_CLOSE => {
                if !effect.is_null() {
                    let obj = (*effect).object as *mut PluginInstance;
                    if !obj.is_null() {
                        (*effect).object = std::ptr::null_mut();
                        drop(Box::from_raw(obj));
                    }
                }
                0
            }
            EFF_SET_PROGRAM => 0,
            EFF_GET_PROGRAM => 0,
            EFF_GET_PROGRAM_NAME => {
                write_c_str(ptr, "Eqlazer Pro Mastering", 24);
                1
            }
            6 => {
                // effGetParamLabel
                write_c_str(ptr, if index == 0 { "" } else { "%" }, 8);
                1
            }
            8 => {
                // effGetParamName
                let name = match index {
                    0 => "Bypass",
                    1 => "SubPunch",
                    2 => "Clarity",
                    3 => "Space3D",
                    4 => "Warmth",
                    5 => "SmartGlue",
                    _ => "Param",
                };
                write_c_str(ptr, name, 16);
                1
            }
            EFF_SET_SAMPLE_RATE => {
                if let Some(inst) = instance_from_effect(effect) {
                    inst.engine.set_sample_rate(opt as f64);
                }
                0
            }
            EFF_SET_BLOCK_SIZE => {
                if let Some(inst) = instance_from_effect(effect) {
                    let bs = (value as usize).clamp(64, 16384);
                    if inst.scratch_in_l.len() < bs {
                        inst.scratch_in_l.resize(bs, 0.0);
                        inst.scratch_in_r.resize(bs, 0.0);
                        inst.scratch_out_l.resize(bs, 0.0);
                        inst.scratch_out_r.resize(bs, 0.0);
                    }
                }
                0
            }
            EFF_MAINS_CHANGED => 0,
            EFF_GET_EFFECT_NAME => {
                write_c_str(ptr, "Eqlazer Pro Studio", 32);
                1
            }
            EFF_GET_VENDOR_STRING => {
                write_c_str(ptr, "Eqlazer Audio", 64);
                1
            }
            EFF_GET_PRODUCT_STRING => {
                write_c_str(ptr, "Eqlazer Pro Studio DSP", 64);
                1
            }
            EFF_GET_VENDOR_VERSION => 1000,
            EFF_GET_VST_VERSION => 2400,
            EFF_GET_PLUG_CATEGORY => 1, // kPlugCategEffect
            EFF_GET_TAIL_SIZE => 0,
            EFF_CAN_DO => {
                if ptr.is_null() {
                    return 0;
                }
                let s = CStr::from_ptr(ptr as *const c_char).to_string_lossy();
                match s.as_ref() {
                    "receiveVstTimeInfo" | "bypass" | "2in2out" => 1,
                    _ => 0,
                }
            }
            _ => 0,
        }
    }))
    .unwrap_or(0)
}

extern "C" fn set_parameter_cb(effect: *mut AEffect, index: i32, parameter: f32) {
    let _ = catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        if let Some(inst) = instance_from_effect(effect) {
            if let Some(ref shm) = inst.shm {
                if shm.is_writable() {
                    let mut p = shm.layout().read_params();
                    let val = parameter.clamp(0.0, 1.0);
                    match index {
                        0 => p.master_enabled = if val >= 0.5 { 1 } else { 0 },
                        1 => p.macro_sub_punch = val * 100.0,
                        2 => p.macro_clarity_air = val * 100.0,
                        3 => p.macro_space_3d = val * 100.0,
                        4 => p.macro_warmth = val * 100.0,
                        5 => p.macro_glue = val * 100.0,
                        _ => {}
                    }
                    shm.layout().write_params(p);
                }
            }
        }
    }));
}

extern "C" fn get_parameter_cb(effect: *mut AEffect, index: i32) -> f32 {
    catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        if let Some(inst) = instance_from_effect(effect) {
            if let Some(ref shm) = inst.shm {
                let p = shm.layout().read_params();
                return match index {
                    0 => if p.master_enabled != 0 { 1.0 } else { 0.0 },
                    1 => p.macro_sub_punch / 100.0,
                    2 => p.macro_clarity_air / 100.0,
                    3 => p.macro_space_3d / 100.0,
                    4 => p.macro_warmth / 100.0,
                    5 => p.macro_glue / 100.0,
                    _ => 0.0,
                };
            }
        }
        0.0
    }))
    .unwrap_or(0.0)
}

extern "C" fn process_replacing_cb(
    effect: *mut AEffect,
    inputs: *mut *mut f32,
    outputs: *mut *mut f32,
    sample_frames: i32,
) {
    let _ = catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        if sample_frames <= 0 || inputs.is_null() || outputs.is_null() {
            return;
        }
        let Some(inst) = instance_from_effect(effect) else {
            return;
        };
        let frames = sample_frames as usize;
        let in0 = *inputs.add(0);
        let in1 = *inputs.add(1);
        let out0 = *outputs.add(0);
        let out1 = *outputs.add(1);
        if in0.is_null() || in1.is_null() || out0.is_null() || out1.is_null() {
            return;
        }

        // Copy inputs into scratch buffers first so in-place processing (inputs == outputs) is 100% safe
        let in_l_slice = std::slice::from_raw_parts(in0, frames);
        let in_r_slice = std::slice::from_raw_parts(in1, frames);
        let out_l_slice = std::slice::from_raw_parts_mut(out0, frames);
        let out_r_slice = std::slice::from_raw_parts_mut(out1, frames);

        let shm_ref = inst.shm.as_ref().map(|h| h.layout());

        if frames <= inst.scratch_in_l.len() {
            inst.scratch_in_l[..frames].copy_from_slice(in_l_slice);
            inst.scratch_in_r[..frames].copy_from_slice(in_r_slice);
            inst.engine.process_block(
                &inst.scratch_in_l[..frames],
                &inst.scratch_in_r[..frames],
                out_l_slice,
                out_r_slice,
                shm_ref,
            );
        } else {
            // Very rare huge buffer fallback: process in 4096-frame chunks
            let mut offset = 0;
            while offset < frames {
                let n = (frames - offset).min(inst.scratch_in_l.len());
                inst.scratch_in_l[..n].copy_from_slice(&in_l_slice[offset..offset + n]);
                inst.scratch_in_r[..n].copy_from_slice(&in_r_slice[offset..offset + n]);
                inst.engine.process_block(
                    &inst.scratch_in_l[..n],
                    &inst.scratch_in_r[..n],
                    &mut out_l_slice[offset..offset + n],
                    &mut out_r_slice[offset..offset + n],
                    shm_ref,
                );
                offset += n;
            }
        }
    }));
}

extern "C" fn process_double_replacing_cb(
    effect: *mut AEffect,
    inputs: *mut *mut f64,
    outputs: *mut *mut f64,
    sample_frames: i32,
) {
    let _ = catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        if sample_frames <= 0 || inputs.is_null() || outputs.is_null() {
            return;
        }
        let Some(inst) = instance_from_effect(effect) else {
            return;
        };
        let frames = sample_frames as usize;
        let in0 = *inputs.add(0);
        let in1 = *inputs.add(1);
        let out0 = *outputs.add(0);
        let out1 = *outputs.add(1);
        if in0.is_null() || in1.is_null() || out0.is_null() || out1.is_null() {
            return;
        }
        let shm_ref = inst.shm.as_ref().map(|h| h.layout());
        let mut offset = 0;
        while offset < frames {
            let n = (frames - offset).min(inst.scratch_in_l.len());
            for i in 0..n {
                inst.scratch_in_l[i] = *in0.add(offset + i) as f32;
                inst.scratch_in_r[i] = *in1.add(offset + i) as f32;
            }
            inst.engine.process_block(
                &inst.scratch_in_l[..n],
                &inst.scratch_in_r[..n],
                &mut inst.scratch_out_l[..n],
                &mut inst.scratch_out_r[..n],
                shm_ref,
            );
            for i in 0..n {
                *out0.add(offset + i) = inst.scratch_out_l[i] as f64;
                *out1.add(offset + i) = inst.scratch_out_r[i] as f64;
            }
            offset += n;
        }
    }));
}

#[no_mangle]
pub extern "C" fn VSTPluginMain(host_callback: HostCallbackProc) -> *mut AEffect {
    catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut boxed = Box::new(PluginInstance::new(host_callback));
        let effect_ptr: *mut AEffect = &mut boxed.effect;
        let raw_inst = Box::into_raw(boxed);
        unsafe {
            (*effect_ptr).object = raw_inst as *mut c_void;
            if let Some(ref shm) = (*raw_inst).shm {
                shm.layout().dsp_heartbeat.fetch_add(1, Ordering::Relaxed);
            }
        }
        effect_ptr
    }))
    .unwrap_or(std::ptr::null_mut())
}
