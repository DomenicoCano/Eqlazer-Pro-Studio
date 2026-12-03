use crate::{DspParams, SharedMemoryLayout, SHM_DIR, SHM_FILE_PATH, SHM_MAGIC, SHM_VERSION};
use std::ffi::OsStr;
use std::fs::{self, OpenOptions};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::ptr::null_mut;
use std::sync::atomic::Ordering;
use windows_sys::Win32::Foundation::{
    CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_ALWAYS,
};
use windows_sys::Win32::System::Memory::{
    CreateFileMappingW, MapViewOfFile, UnmapViewOfFile, FILE_MAP_ALL_ACCESS, FILE_MAP_READ,
    MEMORY_MAPPED_VIEW_ADDRESS, PAGE_READONLY, PAGE_READWRITE,
};

pub struct ShmHandle {
    file_handle: HANDLE,
    mapping_handle: HANDLE,
    view: *mut SharedMemoryLayout,
    writable: bool,
}

unsafe impl Send for ShmHandle {}
unsafe impl Sync for ShmHandle {}

impl ShmHandle {
    pub fn open_or_create(init_if_new: bool) -> Result<Self, String> {
        let dir = Path::new(SHM_DIR);
        if !dir.exists() {
            fs::create_dir_all(dir)
                .map_err(|e| format!("Failed to create SHM directory {}: {e}", SHM_DIR))?;
        }

        let size = std::mem::size_of::<SharedMemoryLayout>();
        let path = Path::new(SHM_FILE_PATH);
        let need_init_file = !path.exists()
            || fs::metadata(path)
                .map(|m| (m.len() as usize) < size)
                .unwrap_or(true);

        if need_init_file && init_if_new {
            let f = OpenOptions::new()
                .create(true)
                .read(true)
                .write(true)
                .open(path)
                .map_err(|e| format!("Failed to pre-size SHM file: {e}"))?;
            f.set_len(size as u64)
                .map_err(|e| format!("Failed to resize SHM file: {e}"))?;
        }

        let wide: Vec<u16> = OsStr::new(SHM_FILE_PATH)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        // Try read/write first; fall back to read-only if opened in a restricted token
        let (file_handle, writable) = unsafe {
            let rw = CreateFileW(
                wide.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                null_mut(),
                OPEN_ALWAYS,
                FILE_ATTRIBUTE_NORMAL,
                null_mut(),
            );
            if rw != INVALID_HANDLE_VALUE {
                (rw, true)
            } else {
                let ro = CreateFileW(
                    wide.as_ptr(),
                    GENERIC_READ,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    null_mut(),
                    OPEN_ALWAYS,
                    FILE_ATTRIBUTE_NORMAL,
                    null_mut(),
                );
                if ro == INVALID_HANDLE_VALUE {
                    return Err("CreateFileW failed for live_dsp.shm".to_string());
                }
                (ro, false)
            }
        };

        let size_low = (size & 0xFFFF_FFFF) as u32;
        let size_high = ((size as u64) >> 32) as u32;
        let mapping_handle = unsafe {
            CreateFileMappingW(
                file_handle,
                null_mut(),
                if writable { PAGE_READWRITE } else { PAGE_READONLY },
                size_high,
                size_low,
                std::ptr::null(),
            )
        };
        if mapping_handle.is_null() {
            unsafe { CloseHandle(file_handle) };
            return Err("CreateFileMappingW failed for live_dsp.shm".to_string());
        }

        let mapped = unsafe {
            MapViewOfFile(
                mapping_handle,
                if writable {
                    FILE_MAP_ALL_ACCESS
                } else {
                    FILE_MAP_READ
                },
                0,
                0,
                size,
            )
        };
        if mapped.Value.is_null() {
            unsafe {
                CloseHandle(mapping_handle);
                CloseHandle(file_handle);
            }
            return Err("MapViewOfFile failed for live_dsp.shm".to_string());
        }

        let view = mapped.Value as *mut SharedMemoryLayout;
        let handle = Self {
            file_handle,
            mapping_handle,
            view,
            writable,
        };

        if writable {
            let layout = handle.layout();
            if layout.magic != SHM_MAGIC || layout.version != SHM_VERSION {
                unsafe {
                    std::ptr::write_bytes(view as *mut u8, 0, size);
                    (*view).magic = SHM_MAGIC;
                    (*view).version = SHM_VERSION;
                }
                layout.active_slot.store(0, Ordering::Release);
                layout.param_gen.store(1, Ordering::Release);
                layout.write_params(DspParams::default());
                layout
                    .phase_corr_bits
                    .store(1.0f32.to_bits(), Ordering::Release);
                layout
                    .lufs_short_bits
                    .store((-60.0f32).to_bits(), Ordering::Release);
            }
        }

        Ok(handle)
    }

    #[inline]
    pub fn layout(&self) -> &SharedMemoryLayout {
        unsafe { &*self.view }
    }

    #[inline]
    pub fn is_writable(&self) -> bool {
        self.writable
    }
}

impl Drop for ShmHandle {
    fn drop(&mut self) {
        unsafe {
            if !self.view.is_null() {
                UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS {
                    Value: self.view as *mut _,
                });
            }
            if !self.mapping_handle.is_null() {
                CloseHandle(self.mapping_handle);
            }
            if self.file_handle != INVALID_HANDLE_VALUE && !self.file_handle.is_null() {
                CloseHandle(self.file_handle);
            }
        }
    }
}
