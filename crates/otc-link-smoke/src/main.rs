//! Validates otc-ffi C ABI symbols are linkable and functional.

use std::ffi::CString;

fn main() {
    let level = CString::new("warn").unwrap();
    unsafe {
        otc_ffi::otc_init_logging(level.as_ptr());
        let ver = std::ffi::CStr::from_ptr(otc_ffi::otc_version());
        println!("version={}", ver.to_string_lossy());
        let name = CString::new("link-smoke").unwrap();
        let rc = otc_ffi::otc_server_init(23981, 23979, name.as_ptr(), 1);
        assert_eq!(rc, 0, "otc_server_init failed");
        for _ in 0..5 {
            let f = otc_ffi::otc_server_on_frame();
            let c = otc_ffi::otc_server_active_clients();
            println!("frame={f} clients={c}");
        }
        let m = otc_ffi::otc_server_metrics_prometheus();
        if !m.is_null() {
            let s = std::ffi::CStr::from_ptr(m).to_string_lossy();
            println!("metrics_contains_frames={}", s.contains("otc_frames"));
        }
        otc_ffi::otc_server_shutdown();
        println!("link-smoke ok");
    }
}
