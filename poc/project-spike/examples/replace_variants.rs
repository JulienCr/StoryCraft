//! Windows only: replace a target that another handle holds open, with `std::fs::rename` and with a
//! direct `MoveFileExW(REPLACE_EXISTING | WRITE_THROUGH)`. The save path uses the first only.
//! `cargo run --release --example replace_variants`

#[cfg(windows)]
fn main() {
    use std::fs::{self, OpenOptions};
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW};

    const FILE_SHARE_READ: u32 = 1;
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("t.fountain");
    let wide = |p: &std::path::Path| p.as_os_str().encode_wide().chain(Some(0)).collect::<Vec<u16>>();
    for (label, share) in [("default share mode (std File)", None), ("FILE_SHARE_READ only (no share-delete)", Some(FILE_SHARE_READ))] {
        for variant in ["std::fs::rename", "MoveFileExW write-through"] {
            fs::write(&target, b"old").unwrap();
            let tmp = dir.path().join("t.tmp");
            fs::write(&tmp, b"new").unwrap();
            let mut o = OpenOptions::new();
            o.read(true);
            if let Some(m) = share {
                o.share_mode(m);
            }
            let held = o.open(&target).unwrap();
            let result = if variant == "std::fs::rename" {
                fs::rename(&tmp, &target).map_err(|e| e.raw_os_error())
            } else {
                let (s, d) = (wide(&tmp), wide(&target));
                // SAFETY: both buffers are NUL-terminated and live until the call returns.
                let ok = unsafe { MoveFileExW(s.as_ptr(), d.as_ptr(), MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH) };
                if ok != 0 { Ok(()) } else { Err(std::io::Error::last_os_error().raw_os_error()) }
            };
            drop(held);
            println!("{label:<42} {variant:<28} {result:?}");
        }
    }
}

#[cfg(not(windows))]
fn main() {
    println!("Windows only");
}
