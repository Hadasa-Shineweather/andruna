//! Volume information for `statfs` and the mount files of `/proc`.

use windows::Wdk::Storage::FileSystem::{FileFsFullSizeInformation, NtQueryVolumeInformationFile};
use windows::Wdk::System::SystemServices::FILE_FS_FULL_SIZE_INFORMATION;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::GetVolumeInformationByHandleW;
use windows::Win32::System::IO::IO_STATUS_BLOCK;

use crate::errno::{Errno, SysResult};

/// `FILE_READ_ONLY_VOLUME`.
const READ_ONLY_VOLUME: u32 = 0x0008_0000;

/// What `statfs` reports about the volume a file is on.
#[derive(Clone, Debug, Default)]
pub struct Volume {
    /// Bytes per allocation unit (cluster).
    pub unit: u64,
    pub total_units: u64,
    /// Free units on the volume.
    pub free_units: u64,
    /// Free units this process may use (quotas).
    pub avail_units: u64,
    /// The file system's name (`NTFS`, `ReFS`, `FAT32`, `exFAT`, ...).
    pub fs_name: String,
    pub read_only: bool,
    /// The longest file name component.
    pub max_name: u32,
}

/// Queries the volume of the open file or directory `h`.
pub fn query(h: HANDLE) -> SysResult<Volume> {
    let mut full = FILE_FS_FULL_SIZE_INFORMATION::default();
    let mut iosb = IO_STATUS_BLOCK::default();
    // SAFETY: `full` is an out buffer of the size passed, the structure
    // the information class returns; `iosb` is a valid status block.
    let st = unsafe {
        NtQueryVolumeInformationFile(
            h,
            &mut iosb,
            &mut full as *mut FILE_FS_FULL_SIZE_INFORMATION as *mut core::ffi::c_void,
            size_of::<FILE_FS_FULL_SIZE_INFORMATION>() as u32,
            FileFsFullSizeInformation,
        )
    };
    if st.is_err() {
        return Err(Errno::from_win32(super::nt_status_to_win32(st)));
    }
    let mut name = [0u16; 64];
    let mut max_name = 0u32;
    let mut flags = 0u32;
    // SAFETY: `h` is a live handle; the buffers are valid for their
    // lengths.
    unsafe {
        GetVolumeInformationByHandleW(
            h,
            None,
            None,
            Some(&mut max_name),
            Some(&mut flags),
            Some(&mut name),
        )
    }
    .map_err(Errno::from)?;
    let n = name.iter().position(|&c| c == 0).unwrap_or(name.len());
    Ok(Volume {
        unit: u64::from(full.SectorsPerAllocationUnit) * u64::from(full.BytesPerSector),
        total_units: full.TotalAllocationUnits.max(0) as u64,
        free_units: full.ActualAvailableAllocationUnits.max(0) as u64,
        avail_units: full.CallerAvailableAllocationUnits.max(0) as u64,
        fs_name: String::from_utf16_lossy(&name[..n]),
        read_only: flags & READ_ONLY_VOLUME != 0,
        max_name,
    })
}
