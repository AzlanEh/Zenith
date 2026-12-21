use super::InstalledApp;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;
use windows_sys::Win32::Graphics::Gdi::HBITMAP;
use windows_sys::Win32::UI::WindowsAndMessaging::HICON;

pub(super) fn resolve_icon_path_windows(icon: &str) -> Option<String> {
    // Registry DisplayIcon values often look like "C:\path\to\app.exe,0" or "C:\path\to\app.ico"
    // Strip the trailing comma+index if present, trimming quotes appropriately.
    let raw = icon.trim().trim_matches('"');
    let clean = if let Some(comma_pos) = raw.rfind(',') {
        let before_comma = raw[..comma_pos].trim().trim_matches('"');
        let after_comma = &raw[comma_pos + 1..];
        if after_comma.trim().parse::<i32>().is_ok() {
            before_comma
        } else {
            raw
        }
    } else {
        raw
    };

    let path = PathBuf::from(clean);
    // Must be an existing file, not a directory
    if !path.is_file() {
        return None;
    }

    // Skip OS protected paths that cause asset protocol access denied errors
    let clean_lower = clean.to_lowercase();
    if clean_lower.contains(r"\windowsapps\") || clean_lower.contains(r"\systemapps\") {
        return None;
    }

    // An .exe can't be displayed by <img>. Extract its icon to a cached .ico
    // so the asset protocol can serve it. Cache keyed by the exe path.
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
    {
        return extract_exe_icon(&path);
    }

    Some(path.to_string_lossy().to_string())
}

/// Extract the associated icon from an .exe into a cached .ico file using the
/// native Windows API (ExtractIconEx -> GetIconInfo -> GetDIBits). Returns the
/// .ico path, cached under %LOCALAPPDATA%\zenith\icons so extraction happens
/// once per exe.
#[cfg(target_os = "windows")]
fn extract_exe_icon(exe_path: &Path) -> Option<String> {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    use windows_sys::Win32::UI::Shell::ExtractIconExW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON};

    let cache_dir = dirs::data_local_dir()
        .map(|d| d.join("zenith").join("icons"))
        .or_else(|| {
            std::env::var("LOCALAPPDATA")
                .ok()
                .map(|d| PathBuf::from(d).join("zenith").join("icons"))
        })?;
    fs::create_dir_all(&cache_dir).ok()?;

    let mut hasher = DefaultHasher::new();
    exe_path.to_string_lossy().hash(&mut hasher);
    let ico_path = cache_dir.join(format!("{}.ico", hasher.finish()));

    if ico_path.exists() {
        return Some(ico_path.to_string_lossy().to_string());
    }

    // Extract the large icon (index 0). Falls back to the small icon when only
    // a small one exists (rare).
    let wide: Vec<u16> = exe_path
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut large: HICON = std::ptr::null_mut();
    let mut small: HICON = std::ptr::null_mut();
    let extracted = unsafe { ExtractIconExW(wide.as_ptr(), 0, &mut large, &mut small, 1) };
    if extracted == 0 {
        return None;
    }
    let chosen = if !large.is_null() { large } else { small };
    let spare = if !large.is_null() && !small.is_null() {
        small
    } else {
        std::ptr::null_mut()
    };
    if chosen.is_null() {
        if !spare.is_null() {
            unsafe { DestroyIcon(spare) };
        }
        return None;
    }

    let written = unsafe { icon_to_ico(chosen, &ico_path) };

    if !spare.is_null() {
        unsafe { DestroyIcon(spare) };
    }
    unsafe { DestroyIcon(chosen) };

    if written {
        Some(ico_path.to_string_lossy().to_string())
    } else {
        None
    }
}

/// Render an HICON to a standard 32bpp .ico file (XOR + AND mask).
#[cfg(target_os = "windows")]
unsafe fn icon_to_ico(hicon: HICON, ico_path: &Path) -> bool {
    use windows_sys::Win32::Graphics::Gdi::DeleteObject;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetIconInfo, ICONINFO};

    let mut info: ICONINFO = std::mem::zeroed();
    if GetIconInfo(hicon, &mut info) == 0 {
        return false;
    }
    let color_hbm = info.hbmColor;
    let mask_hbm = info.hbmMask;

    let mut ok = false;
    if !color_hbm.is_null() {
        if let Some((w, h, color_bgra)) = bitmap_to_bgra(color_hbm) {
            // Legacy icons carry transparency in the AND mask instead of an
            // alpha channel. Detect real alpha; if absent, build the mask.
            let has_alpha = color_bgra
                .chunks_exact(4)
                .any(|px| px[3] > 0 && px[3] < 255);
            let and_mask = if has_alpha || mask_hbm.is_null() {
                vec![0u8; (row_bytes(w) * h) as usize]
            } else if let Some((_, _, mask_bgra)) = bitmap_to_bgra(mask_hbm) {
                compute_and_mask(w, h, &mask_bgra)
            } else {
                vec![0u8; (row_bytes(w) * h) as usize]
            };
            ok = std::fs::write(ico_path, build_ico(w, h, &color_bgra, &and_mask)).is_ok();
        }
    }

    if !color_hbm.is_null() {
        DeleteObject(color_hbm as _);
    }
    if !mask_hbm.is_null() {
        DeleteObject(mask_hbm as _);
    }
    ok
}

/// Monochrome AND-mask rows are padded to 32-bit boundaries.
#[cfg(target_os = "windows")]
fn row_bytes(width: u32) -> u32 {
    width.div_ceil(32) * 4
}

/// Build the AND mask (1 bit per pixel, MSB-first, 1 = transparent) from a
/// 32bpp monochrome conversion of the icon's mask bitmap (white = transparent).
#[cfg(target_os = "windows")]
fn compute_and_mask(width: u32, height: u32, mask_bgra: &[u8]) -> Vec<u8> {
    let rb = row_bytes(width) as usize;
    let mut and = vec![0u8; rb * height as usize];
    for y in 0..height as usize {
        for x in 0..width as usize {
            if mask_bgra[(y * width as usize + x) * 4] > 0 {
                and[y * rb + x / 8] |= 0x80 >> (x % 8);
            }
        }
    }
    and
}

/// Serialize a 32bpp icon: ICONDIR + ICONDIRENTRY + BITMAPINFOHEADER (2x
/// height) + XOR bitmap + AND mask.
#[cfg(target_os = "windows")]
fn build_ico(width: u32, height: u32, xor_bgra: &[u8], and_mask: &[u8]) -> Vec<u8> {
    use windows_sys::Win32::Graphics::Gdi::BI_RGB;

    let xor_size = width * height * 4;
    let bytes_in_res = 40 + xor_size + and_mask.len() as u32;
    let mut out = Vec::with_capacity(22 + bytes_in_res as usize);

    // ICONDIR
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    // ICONDIRENTRY
    out.push(if width >= 256 { 0 } else { width as u8 });
    out.push(if height >= 256 { 0 } else { height as u8 });
    out.push(0); // color count
    out.push(0); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // planes
    out.extend_from_slice(&32u16.to_le_bytes()); // bit count
    out.extend_from_slice(&bytes_in_res.to_le_bytes());
    out.extend_from_slice(&22u32.to_le_bytes()); // image offset = 6 + 16
                                                 // BITMAPINFOHEADER (height doubled: XOR + AND)
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(width as i32).to_le_bytes());
    out.extend_from_slice(&((height as i32) * 2).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&BI_RGB.to_le_bytes());
    out.extend_from_slice(&xor_size.to_le_bytes());
    out.extend_from_slice(&[0u8; 16]);
    // XOR bitmap (BGRA, bottom-up DIB)
    out.extend_from_slice(xor_bgra);
    // AND mask
    out.extend_from_slice(and_mask);
    out
}

/// Read an HBITMAP as top-down 32bpp BGRA. Returns (width, height, pixels).
#[cfg(target_os = "windows")]
unsafe fn bitmap_to_bgra(hbm: HBITMAP) -> Option<(u32, u32, Vec<u8>)> {
    use windows_sys::Win32::Graphics::Gdi::{
        CreateCompatibleDC, DeleteDC, GetDIBits, GetObjectW, BITMAP, BITMAPINFO, BITMAPINFOHEADER,
        BI_RGB, DIB_RGB_COLORS, HDC,
    };

    let mut bmp: BITMAP = std::mem::zeroed();
    if GetObjectW(
        hbm as _,
        std::mem::size_of::<BITMAP>() as i32,
        &mut bmp as *mut _ as *mut std::ffi::c_void,
    ) == 0
    {
        return None;
    }
    let w = bmp.bmWidth as u32;
    let h = bmp.bmHeight as u32;
    if w == 0 || h == 0 {
        return None;
    }

    let hdc: HDC = CreateCompatibleDC(std::ptr::null_mut());
    if hdc.is_null() {
        return None;
    }

    // Negative height requests top-down row order.
    let mut bmi: BITMAPINFO = std::mem::zeroed();
    bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = w as i32;
    bmi.bmiHeader.biHeight = -(h as i32);
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB;

    let mut buf = vec![0u8; (w * h * 4) as usize];
    let lines = GetDIBits(
        hdc,
        hbm,
        0,
        h,
        buf.as_mut_ptr() as *mut std::ffi::c_void,
        &mut bmi,
        DIB_RGB_COLORS,
    );
    DeleteDC(hdc);
    if lines == 0 {
        return None;
    }
    Some((w, h, buf))
}

pub(super) fn get_installed_apps_windows() -> Vec<InstalledApp> {
    let mut apps = Vec::new();

    // 1. Scan registry for standard installed programs (winreg - < 5ms)
    let t = Instant::now();
    scan_registry_apps(&mut apps);
    tracing::info!(
        elapsed_ms = t.elapsed().as_millis(),
        count = apps.len(),
        "Registry scan complete"
    );

    // 2. Scan Start Menu shortcuts natively using Win32 IShellLink COM (< 10ms, 0% CPU)
    let t = Instant::now();
    scan_start_menu_shortcuts_native(&mut apps);
    tracing::info!(
        elapsed_ms = t.elapsed().as_millis(),
        count = apps.len(),
        "Native Start Menu scan complete"
    );

    // 3. Scan UWP apps natively via Windows Registry (< 5ms)
    let t = Instant::now();
    scan_uwp_apps_native(&mut apps);
    tracing::info!(
        elapsed_ms = t.elapsed().as_millis(),
        count = apps.len(),
        "Native UWP scan complete"
    );

    // Sort by name
    apps.sort_by_key(|a| a.name.to_lowercase());

    // Deduplicate by name
    apps.dedup_by(|a, b| a.name.to_lowercase() == b.name.to_lowercase());

    // Filter out Zenith itself
    apps.retain(|a| !a.name.eq_ignore_ascii_case("zenith"));

    apps
}

#[cfg(target_os = "windows")]
const CLSID_SHELL_LINK: windows_sys::core::GUID = windows_sys::core::GUID {
    data1: 0x00021401,
    data2: 0x0000,
    data3: 0x0000,
    data4: [0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
};

#[cfg(target_os = "windows")]
const IID_ISHELL_LINK_W: windows_sys::core::GUID = windows_sys::core::GUID {
    data1: 0x000214f9,
    data2: 0x0000,
    data3: 0x0000,
    data4: [0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
};

#[cfg(target_os = "windows")]
const IID_IPERSIST_FILE: windows_sys::core::GUID = windows_sys::core::GUID {
    data1: 0x0000010b,
    data2: 0x0000,
    data3: 0x0000,
    data4: [0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
};

/// Resolve a .lnk shortcut target natively using COM interface with binary parse fallback.
#[cfg(target_os = "windows")]
fn resolve_shortcut_target_native(lnk_path: &Path) -> Option<PathBuf> {
    if let Some(target) = resolve_shortcut_target_com(lnk_path) {
        return Some(target);
    }
    resolve_shortcut_target_binary(lnk_path)
}

#[cfg(target_os = "windows")]
fn resolve_shortcut_target_com(lnk_path: &Path) -> Option<PathBuf> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::MAX_PATH;
    use windows_sys::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, STGM_READ,
    };
    use windows_sys::Win32::UI::Shell::SLGP_RAWPATH;

    unsafe {
        let _hr = CoInitializeEx(
            std::ptr::null_mut(),
            (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
        );

        let mut shell_link: *mut std::ffi::c_void = std::ptr::null_mut();
        let hr = CoCreateInstance(
            &CLSID_SHELL_LINK,
            std::ptr::null_mut(),
            CLSCTX_INPROC_SERVER,
            &IID_ISHELL_LINK_W,
            &mut shell_link,
        );

        if hr < 0 || shell_link.is_null() {
            CoUninitialize();
            return None;
        }

        #[repr(C)]
        struct IShellLinkWVtbl {
            query_interface: unsafe extern "system" fn(
                this: *mut std::ffi::c_void,
                riid: *const windows_sys::core::GUID,
                ppv: *mut *mut std::ffi::c_void,
            ) -> i32,
            add_ref: unsafe extern "system" fn(this: *mut std::ffi::c_void) -> u32,
            release: unsafe extern "system" fn(this: *mut std::ffi::c_void) -> u32,
            get_path: unsafe extern "system" fn(
                this: *mut std::ffi::c_void,
                psz_file: *mut u16,
                cch: i32,
                pfd: *mut std::ffi::c_void,
                f_flags: u32,
            ) -> i32,
            get_id_list: *const std::ffi::c_void,
            set_id_list: *const std::ffi::c_void,
            get_description: *const std::ffi::c_void,
            set_description: *const std::ffi::c_void,
            get_working_directory: *const std::ffi::c_void,
            set_working_directory: *const std::ffi::c_void,
            get_arguments: *const std::ffi::c_void,
            set_arguments: *const std::ffi::c_void,
            get_hotkey: *const std::ffi::c_void,
            set_hotkey: *const std::ffi::c_void,
            get_show_cmd: *const std::ffi::c_void,
            set_show_cmd: *const std::ffi::c_void,
            get_icon_location: *const std::ffi::c_void,
            set_icon_location: *const std::ffi::c_void,
            set_relative_path: *const std::ffi::c_void,
            resolve: *const std::ffi::c_void,
            set_path: *const std::ffi::c_void,
        }

        #[repr(C)]
        struct IPersistFileVtbl {
            query_interface: unsafe extern "system" fn(
                this: *mut std::ffi::c_void,
                riid: *const windows_sys::core::GUID,
                ppv: *mut *mut std::ffi::c_void,
            ) -> i32,
            add_ref: unsafe extern "system" fn(this: *mut std::ffi::c_void) -> u32,
            release: unsafe extern "system" fn(this: *mut std::ffi::c_void) -> u32,
            get_class_id: *const std::ffi::c_void,
            is_dirty: *const std::ffi::c_void,
            load: unsafe extern "system" fn(
                this: *mut std::ffi::c_void,
                psz_file_name: *const u16,
                dw_mode: u32,
            ) -> i32,
            save: *const std::ffi::c_void,
            save_completed: *const std::ffi::c_void,
            get_cur_file: *const std::ffi::c_void,
        }

        let link_vtbl = *(shell_link as *mut *mut IShellLinkWVtbl);
        let mut persist_file: *mut std::ffi::c_void = std::ptr::null_mut();

        let query_hr =
            ((*link_vtbl).query_interface)(shell_link, &IID_IPERSIST_FILE, &mut persist_file);

        let mut target_path = None;

        if query_hr >= 0 && !persist_file.is_null() {
            let pf_vtbl = *(persist_file as *mut *mut IPersistFileVtbl);
            let wide_path: Vec<u16> = lnk_path
                .as_os_str()
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();

            let load_hr = ((*pf_vtbl).load)(persist_file, wide_path.as_ptr(), STGM_READ);
            if load_hr >= 0 {
                let mut buffer = [0u16; MAX_PATH as usize];
                let get_path_hr = ((*link_vtbl).get_path)(
                    shell_link,
                    buffer.as_mut_ptr(),
                    MAX_PATH as i32,
                    std::ptr::null_mut(),
                    SLGP_RAWPATH as u32,
                );

                if get_path_hr >= 0 {
                    let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
                    if len > 0 {
                        let path_str = String::from_utf16_lossy(&buffer[..len]);
                        if !path_str.trim().is_empty() {
                            target_path = Some(PathBuf::from(path_str));
                        }
                    }
                }
            }
            ((*pf_vtbl).release)(persist_file);
        }

        ((*link_vtbl).release)(shell_link);
        CoUninitialize();

        target_path
    }
}

#[cfg(target_os = "windows")]
fn resolve_shortcut_target_binary(lnk_path: &Path) -> Option<PathBuf> {
    let bytes = fs::read(lnk_path).ok()?;
    if bytes.len() < 76 || bytes[0..4] != [0x4C, 0x00, 0x00, 0x00] {
        return None;
    }
    let content = String::from_utf8_lossy(&bytes);
    for word in content.split('\0') {
        let trimmed = word.trim_matches(|c: char| c.is_control() || c == '"' || c == '\'');
        if (trimmed.starts_with("C:\\")
            || trimmed.starts_with("D:\\")
            || trimmed.starts_with("E:\\"))
            && trimmed.to_lowercase().ends_with(".exe")
        {
            let p = PathBuf::from(trimmed);
            if p.exists() {
                return Some(p);
            }
        }
    }
    None
}

/// Recursively scan Start Menu directories for .lnk shortcut files natively in Rust.
#[cfg(target_os = "windows")]
fn scan_start_menu_shortcuts_native(apps: &mut Vec<InstalledApp>) {
    let mut dirs = Vec::new();

    if let Ok(common) = std::env::var("PROGRAMDATA") {
        dirs.push(PathBuf::from(common).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        dirs.push(PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    if let Ok(local_appdata) = std::env::var("LOCALAPPDATA") {
        dirs.push(PathBuf::from(local_appdata).join(r"Microsoft\Windows\Application Shortcuts"));
    }

    let skip_keywords = [
        "uninstall",
        "readme",
        "help",
        "license",
        "changelog",
        "release notes",
        "website",
        "documentation",
    ];

    for dir in dirs {
        if dir.exists() && dir.is_dir() {
            walk_lnk_directory(&dir, 0, 4, &skip_keywords, apps);
        }
    }
}

#[cfg(target_os = "windows")]
fn walk_lnk_directory(
    dir: &Path,
    depth: usize,
    max_depth: usize,
    skip_keywords: &[&str],
    apps: &mut Vec<InstalledApp>,
) {
    if depth > max_depth {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk_lnk_directory(&path, depth + 1, max_depth, skip_keywords, apps);
            continue;
        }

        if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"))
        {
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };

            let lower_name = stem.to_lowercase();
            if skip_keywords.iter().any(|k| lower_name.contains(k)) {
                continue;
            }

            if apps.iter().any(|a| a.name.eq_ignore_ascii_case(stem)) {
                continue;
            }

            if let Some(target) = resolve_shortcut_target_native(&path) {
                if target
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
                    && target.exists()
                {
                    let target_str = target.to_string_lossy().to_string();
                    apps.push(InstalledApp {
                        name: stem.to_string(),
                        exec: Some(target_str.clone()),
                        icon: Some(target_str),
                        desktop_file: path
                            .file_name()
                            .map(|f| f.to_string_lossy().to_string())
                            .unwrap_or_default(),
                        categories: Vec::new(),
                        tracked_name: None,
                    });
                }
            }
        }
    }
}

/// Scan Windows registry for installed programs
#[cfg(target_os = "windows")]
fn scan_registry_apps(apps: &mut Vec<InstalledApp>) {
    use winreg::enums::*;
    use winreg::RegKey;

    let registry_paths = [
        (
            HKEY_LOCAL_MACHINE,
            "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
        ),
        (
            HKEY_LOCAL_MACHINE,
            "SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
        ),
        (
            HKEY_CURRENT_USER,
            "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
        ),
    ];

    for (hkey, path) in &registry_paths {
        let Ok(key) = RegKey::predef(*hkey).open_subkey_with_flags(path, KEY_READ) else {
            continue;
        };

        for name in key.enum_keys().flatten() {
            let Ok(subkey) = key.open_subkey_with_flags(&name, KEY_READ) else {
                continue;
            };

            // Skip system components, hidden entries, and sub-components
            let is_system: bool = subkey.get_value("SystemComponent").unwrap_or(0u32) == 1;
            let no_display: bool = subkey.get_value("NoDisplay").unwrap_or(0u32) == 1;
            let is_parent: bool = subkey.get_value::<String, _>("ParentKeyName").is_ok();
            if is_system || no_display || is_parent {
                continue;
            }

            let display_name: String = match subkey.get_value("DisplayName") {
                Ok(name) => name,
                Err(_) => continue,
            };

            // Skip if name is empty or already exists
            if display_name.is_empty() || apps.iter().any(|a| a.name == display_name) {
                continue;
            }

            let install_location: Option<String> = subkey.get_value("InstallLocation").ok();
            let display_icon: Option<String> = subkey.get_value("DisplayIcon").ok();

            apps.push(InstalledApp {
                name: display_name,
                exec: install_location,
                icon: display_icon,
                desktop_file: name,
                categories: Vec::new(),
                tracked_name: None,
            });
        }
    }
}

/// Scan Windows Store (UWP/AppX) apps natively via Windows Registry (< 5ms, no PowerShell).
#[cfg(target_os = "windows")]
fn scan_uwp_apps_native(apps: &mut Vec<InstalledApp>) {
    use winreg::enums::*;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let path = "Software\\Classes\\Local Settings\\Software\\Microsoft\\Windows\\CurrentVersion\\AppModel\\Repository\\Packages";

    let Ok(key) = hkcu.open_subkey_with_flags(path, KEY_READ) else {
        return;
    };

    for name in key.enum_keys().flatten() {
        let Ok(subkey) = key.open_subkey_with_flags(&name, KEY_READ) else {
            continue;
        };

        let display_name: String = match subkey.get_value("DisplayName") {
            Ok(n) => n,
            Err(_) => continue,
        };

        // Resource strings look like @{PackageName?ms-resource://...} - skip unresolved raw strings
        if display_name.starts_with('@') || display_name.trim().is_empty() {
            continue;
        }

        if apps
            .iter()
            .any(|a| a.name.eq_ignore_ascii_case(&display_name))
        {
            continue;
        }

        let package_id: String = subkey.get_value("PackageID").unwrap_or_default();
        let install_location: Option<String> = subkey.get_value("PackageRootFolder").ok();

        apps.push(InstalledApp {
            name: display_name,
            exec: install_location
                .clone()
                .map(|_| format!("explorer.exe shell:AppsFolder\\{}", package_id)),
            icon: None,
            desktop_file: name,
            categories: Vec::new(),
            tracked_name: None,
        });
    }
}
