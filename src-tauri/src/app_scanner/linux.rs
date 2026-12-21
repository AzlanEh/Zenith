use super::InstalledApp;
use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};

/// Linux: resolve an XDG icon name (e.g. "firefox") or an absolute path to a PNG/SVG file.
#[cfg(target_os = "linux")]
/// Canonicalize a path, resolving any symlinks.
/// Falls back to the original string if canonicalization fails (e.g. broken symlink).
fn canonicalize_path(path: &PathBuf) -> String {
    let s = std::fs::canonicalize(path)
        .unwrap_or_else(|_| path.clone())
        .to_string_lossy()
        .to_string();
    #[cfg(target_os = "windows")]
    {
        if let Some(stripped) = s.strip_prefix(r"\\?\UNC\") {
            return format!(r"\\{}", stripped);
        }
        if let Some(stripped) = s.strip_prefix(r"\\?\") {
            return stripped.to_string();
        }
    }
    s
}

#[cfg(target_os = "linux")]
fn push_unique_path(paths: &mut Vec<PathBuf>, path: PathBuf) {
    if !paths.iter().any(|p| p == &path) {
        paths.push(path);
    }
}

#[cfg(target_os = "linux")]
fn find_icon_recursive(
    root: &Path,
    icon_stem: &str,
    extensions: &[&str],
    max_depth: usize,
) -> Option<String> {
    if !root.exists() || !root.is_dir() {
        return None;
    }

    let mut queue: VecDeque<(PathBuf, usize)> = VecDeque::new();
    queue.push_back((root.to_path_buf(), 0));

    while let Some((dir, depth)) = queue.pop_front() {
        if depth > max_depth {
            continue;
        }

        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };

        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if depth < max_depth {
                    queue.push_back((path, depth + 1));
                }
                continue;
            }

            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if stem != icon_stem {
                continue;
            }

            let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                continue;
            };
            if extensions
                .iter()
                .any(|known| known.eq_ignore_ascii_case(ext))
            {
                return Some(canonicalize_path(&path));
            }
        }
    }

    None
}

#[cfg(target_os = "linux")]
pub(super) fn resolve_icon_path_linux(icon: &str) -> Option<String> {
    let icon = icon.trim().trim_matches('"');
    let path = PathBuf::from(icon);

    // If the icon is already an absolute path and the file exists, return the
    // canonicalized path (resolves any symlinks so the Tauri asset scope check passes).
    if path.is_absolute() && path.exists() {
        return Some(canonicalize_path(&path));
    }

    // Icon is a theme name — search standard XDG icon directories.
    // Preferred sizes (largest first so we get the best quality).
    let preferred_sizes = [
        "256x256", "128x128", "64x64", "48x48", "scalable", "32x32", "24x24", "22x22", "16x16",
    ];
    let extensions = ["png", "svg", "svgz", "xpm"];

    // Build search paths: user overrides first, then system paths.
    let mut search_dirs: Vec<PathBuf> = Vec::new();

    if let Some(home) = dirs::home_dir() {
        let user_icons = home.join(".local/share/icons");
        let user_dot_icons = home.join(".icons");
        search_dirs.push(user_icons.clone());
        search_dirs.push(user_dot_icons.clone());
        // Some apps (e.g. AppImages, manually installed) store their icons here
        search_dirs.push(home.join(".local/share/applications/icons"));

        // Include user theme directories dynamically (e.g. Tela, Yaru, Colloid)
        for root in [&user_icons, &user_dot_icons] {
            if root.exists() {
                if let Ok(entries) = fs::read_dir(root) {
                    for entry in entries.flatten() {
                        let dir = entry.path();
                        if dir.is_dir() {
                            push_unique_path(&mut search_dirs, dir);
                        }
                    }
                }
            }
        }
    }

    // Pixmaps (many apps install icons here directly by name)
    search_dirs.push(PathBuf::from("/usr/share/pixmaps"));

    // Common icon theme bases
    let icon_base_dirs = [
        "/usr/share/icons/hicolor",
        "/usr/share/icons/Papirus",
        "/usr/share/icons/breeze",
        "/usr/share/icons/gnome",
        "/usr/share/icons/Adwaita",
        "/usr/share/icons/oxygen",
        "/usr/share/icons/elementary",
        "/usr/share/icons/Numix",
    ];

    // Include all system icon themes dynamically so icons from non-hardcoded themes resolve.
    let mut dynamic_icon_bases: Vec<PathBuf> = icon_base_dirs.iter().map(PathBuf::from).collect();
    let system_icons_root = PathBuf::from("/usr/share/icons");
    if system_icons_root.exists() {
        if let Ok(entries) = fs::read_dir(&system_icons_root) {
            for entry in entries.flatten() {
                let dir = entry.path();
                if dir.is_dir() {
                    push_unique_path(&mut dynamic_icon_bases, dir);
                }
            }
        }
    }

    // If icon already contains an extension, try direct lookups first.
    let has_known_ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|ext| {
            extensions
                .iter()
                .any(|known| known.eq_ignore_ascii_case(ext))
        })
        .unwrap_or(false);

    if has_known_ext {
        // Relative icon paths appear in some desktop files (e.g. "hicolor/128x128/apps/foo.png")
        for base in dynamic_icon_bases.iter().chain(search_dirs.iter()) {
            let candidate = base.join(&path);
            if candidate.exists() {
                return Some(canonicalize_path(&candidate));
            }
        }

        // Flat icon filename in common dirs
        for dir in &search_dirs {
            let candidate = dir.join(icon);
            if candidate.exists() {
                return Some(canonicalize_path(&candidate));
            }
        }
    }

    let icon_stem = if has_known_ext {
        path.file_stem().and_then(|s| s.to_str()).unwrap_or(icon)
    } else {
        icon
    };

    // For icon name resolution, first try hicolor theme (the fallback theme per FreeDesktop spec)
    for size in &preferred_sizes {
        for base in &dynamic_icon_bases {
            for ext in &extensions {
                let candidate = base
                    .join(size)
                    .join("apps")
                    .join(format!("{}.{}", icon_stem, ext));
                if candidate.exists() {
                    return Some(canonicalize_path(&candidate));
                }
            }
        }
    }

    // Also try pixmaps directory directly (flat layout, no size subdirs)
    for ext in &extensions {
        let candidate = PathBuf::from("/usr/share/pixmaps").join(format!("{}.{}", icon_stem, ext));
        if candidate.exists() {
            return Some(canonicalize_path(&candidate));
        }
    }

    // Try user icon dirs flat
    for dir in &search_dirs {
        for ext in &extensions {
            let candidate = dir.join(format!("{}.{}", icon_stem, ext));
            if candidate.exists() {
                return Some(canonicalize_path(&candidate));
            }
        }
    }

    // Try Flatpak exports icon paths
    let flatpak_icon_dirs = ["/var/lib/flatpak/exports/share/icons/hicolor"];
    for size in &preferred_sizes {
        for base in &flatpak_icon_dirs {
            for ext in &extensions {
                let candidate = PathBuf::from(base)
                    .join(size)
                    .join("apps")
                    .join(format!("{}.{}", icon_stem, ext));
                if candidate.exists() {
                    return Some(canonicalize_path(&candidate));
                }
            }
        }
    }

    // User flatpak icons
    if let Some(home) = dirs::home_dir() {
        let user_flatpak_base = home.join(".local/share/flatpak/exports/share/icons/hicolor");
        for size in &preferred_sizes {
            for ext in &extensions {
                let candidate = user_flatpak_base
                    .join(size)
                    .join("apps")
                    .join(format!("{}.{}", icon_stem, ext));
                if candidate.exists() {
                    return Some(canonicalize_path(&candidate));
                }
            }
        }
    }

    // Flatpak app install directories (icons bundled inside each app)
    let mut flatpak_app_roots = vec![PathBuf::from("/var/lib/flatpak/app")];
    if let Some(home) = dirs::home_dir() {
        flatpak_app_roots.push(home.join(".local/share/flatpak/app"));
    }

    for root in &flatpak_app_roots {
        let app_hicolor = root
            .join(icon_stem)
            .join("current/active/files/share/icons/hicolor");
        for size in &preferred_sizes {
            for ext in &extensions {
                let candidate = app_hicolor
                    .join(size)
                    .join("apps")
                    .join(format!("{}.{}", icon_stem, ext));
                if candidate.exists() {
                    return Some(canonicalize_path(&candidate));
                }
            }
        }
    }

    // Last-resort fallback for odd app icon locations
    let mut recursive_roots = vec![
        PathBuf::from("/usr/share/icons"),
        PathBuf::from("/usr/share/pixmaps"),
        PathBuf::from("/usr/share"),
    ];
    if let Some(home) = dirs::home_dir() {
        recursive_roots.push(home.join(".local/share/icons"));
        recursive_roots.push(home.join(".icons"));
        recursive_roots.push(home.join(".local/share/flatpak/app"));
    }

    for root in &recursive_roots {
        if let Some(found) = find_icon_recursive(root, icon_stem, &extensions, 6) {
            return Some(found);
        }
    }

    None
}

/// Get all installed applications from .desktop files (Linux)
#[cfg(target_os = "linux")]
pub(super) fn get_installed_apps_linux() -> Vec<InstalledApp> {
    let mut apps = Vec::new();

    // Standard locations for .desktop files
    let desktop_dirs = vec![
        PathBuf::from("/usr/share/applications"),
        PathBuf::from("/usr/local/share/applications"),
        dirs::home_dir()
            .map(|h| h.join(".local/share/applications"))
            .unwrap_or_default(),
        // Flatpak apps
        PathBuf::from("/var/lib/flatpak/exports/share/applications"),
        dirs::home_dir()
            .map(|h| h.join(".local/share/flatpak/exports/share/applications"))
            .unwrap_or_default(),
        // Snap apps
        PathBuf::from("/var/lib/snapd/desktop/applications"),
    ];

    for dir in desktop_dirs {
        if dir.exists() && dir.is_dir() {
            if let Ok(entries) = fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.extension().is_some_and(|ext| ext == "desktop") {
                        if let Some(app) = parse_desktop_file(&path) {
                            if let Some(existing) = apps.iter_mut().find(|a: &&mut InstalledApp| {
                                a.name.eq_ignore_ascii_case(&app.name)
                            }) {
                                let existing_score = score_installed_app(existing);
                                let incoming_score = score_installed_app(&app);

                                if incoming_score > existing_score {
                                    *existing = app;
                                } else {
                                    if existing.icon.is_none() && app.icon.is_some() {
                                        existing.icon = app.icon;
                                    }
                                    if existing.exec.is_none() && app.exec.is_some() {
                                        existing.exec = app.exec;
                                    }
                                    if existing.categories.is_empty() && !app.categories.is_empty()
                                    {
                                        existing.categories = app.categories;
                                    }
                                }
                            } else {
                                apps.push(app);
                            }
                        }
                    }
                }
            }
        }
    }

    // Sort by name
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps.retain(|a| !a.name.eq_ignore_ascii_case("zenith"));
    apps
}

fn parse_desktop_file(path: &PathBuf) -> Option<InstalledApp> {
    let content = fs::read_to_string(path).ok()?;

    let mut name: Option<String> = None;
    let mut exec: Option<String> = None;
    let mut icon: Option<String> = None;
    let mut categories: Vec<String> = Vec::new();
    let mut no_display = false;
    let mut hidden = false;
    let mut terminal = false;
    let mut app_type: Option<String> = None;

    let mut in_desktop_entry = false;

    for line in content.lines() {
        let line = line.trim();

        // Track which section we're in
        if line.starts_with('[') {
            in_desktop_entry = line == "[Desktop Entry]";
            continue;
        }

        if !in_desktop_entry {
            continue;
        }

        if let Some((key, value)) = line.split_once('=') {
            let key = key.trim();
            let value = value.trim();

            let key_lower = key.to_lowercase();

            if key_lower == "nodisplay" || key_lower.starts_with("nodisplay[") {
                if value.eq_ignore_ascii_case("true")
                    || value == "1"
                    || value.eq_ignore_ascii_case("yes")
                {
                    no_display = true;
                }
            } else if key_lower == "hidden" || key_lower.starts_with("hidden[") {
                if value.eq_ignore_ascii_case("true")
                    || value == "1"
                    || value.eq_ignore_ascii_case("yes")
                {
                    hidden = true;
                }
            } else if key_lower == "terminal" {
                if value.eq_ignore_ascii_case("true")
                    || value == "1"
                    || value.eq_ignore_ascii_case("yes")
                {
                    terminal = true;
                }
            } else {
                match key {
                    "Name" if name.is_none() => name = Some(value.to_string()),
                    "Exec" => exec = Some(clean_exec(value)),
                    "Icon" => icon = Some(value.to_string()),
                    "Categories" => {
                        categories = value
                            .split(';')
                            .filter(|s| !s.is_empty())
                            .map(|s| s.to_string())
                            .collect();
                    }
                    "Type" => app_type = Some(value.to_string()),
                    _ => {}
                }
            }
        }
    }

    // Skip hidden apps, terminal CLI tools, non-application types, or apps without names
    if no_display || hidden || terminal {
        return None;
    }

    if app_type.as_deref() != Some("Application") {
        return None;
    }

    let name = name?;

    // Skip some system utilities that aren't useful to track
    let skip_names = [
        "Desktop",
        "Files",
        "Software",
        "Settings",
        "Terminal",
        "Archive Manager",
        "Disk Usage",
        "System Monitor",
    ];

    if skip_names.iter().any(|s| name.eq_ignore_ascii_case(s)) {
        return None;
    }

    Some(InstalledApp {
        name,
        exec,
        icon,
        desktop_file: path.file_name()?.to_string_lossy().to_string(),
        categories,
        tracked_name: None,
    })
}

/// Clean the Exec field by removing field codes like %u, %U, %f, %F, etc. (Linux only)
#[cfg(target_os = "linux")]
fn clean_exec(exec: &str) -> String {
    let mut result = exec.to_string();
    // Remove common field codes
    for code in &[
        "%u", "%U", "%f", "%F", "%i", "%c", "%k", "%d", "%D", "%n", "%N", "%v", "%m",
    ] {
        result = result.replace(code, "");
    }
    result.trim().to_string()
}

#[cfg(target_os = "linux")]
fn score_installed_app(app: &InstalledApp) -> usize {
    let mut score = 0;
    if app.icon.as_ref().is_some_and(|s| !s.trim().is_empty()) {
        score += 4;
    }
    if app.exec.as_ref().is_some_and(|s| !s.trim().is_empty()) {
        score += 2;
    }
    if !app.categories.is_empty() {
        score += 1;
    }
    if app
        .desktop_file
        .to_lowercase()
        .contains(&app.name.to_lowercase().replace(' ', ""))
    {
        score += 1;
    }
    score
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn test_parse_desktop_file_filters_nodisplay_and_hidden() {
        let temp_dir =
            std::env::temp_dir().join(format!("zenith_desktop_test_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&temp_dir);

        let desktop_nodisplay = temp_dir.join("test_nodisplay.desktop");
        std::fs::write(
            &desktop_nodisplay,
            "[Desktop Entry]\nType=Application\nName=Secret App\nExec=secret\nNoDisplay=true\n",
        )
        .unwrap();

        assert!(parse_desktop_file(&desktop_nodisplay).is_none());

        let desktop_hidden = temp_dir.join("test_hidden.desktop");
        std::fs::write(
            &desktop_hidden,
            "[Desktop Entry]\nType=Application\nName=Hidden App\nExec=hidden\nHidden=true\n",
        )
        .unwrap();

        assert!(parse_desktop_file(&desktop_hidden).is_none());

        let desktop_valid = temp_dir.join("test_valid.desktop");
        std::fs::write(
            &desktop_valid,
            "[Desktop Entry]\nType=Application\nName=Normal App\nExec=normal\n",
        )
        .unwrap();

        let app = parse_desktop_file(&desktop_valid).expect("should parse valid app");
        assert_eq!(app.name, "Normal App");

        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
