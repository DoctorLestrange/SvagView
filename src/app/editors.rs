use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Debug)]
pub struct SvgEditor {
    pub id: String,
    pub name: String,
    pub icon_text: String,
    pub executable: PathBuf,
}

pub fn detect_editors() -> Vec<SvgEditor> {
    let mut editors = Vec::new();

    // 1. Inkscape
    if let Some(path) = find_inkscape() {
        editors.push(SvgEditor {
            id: "inkscape".to_string(),
            name: "Inkscape".to_string(),
            icon_text: "🖌️".to_string(),
            executable: path,
        });
    }

    // 2. Adobe Illustrator
    if let Some(path) = find_illustrator() {
        editors.push(SvgEditor {
            id: "illustrator".to_string(),
            name: "Illustrator".to_string(),
            icon_text: "🎨".to_string(),
            executable: path,
        });
    }

    // 3. CorelDRAW
    if let Some(path) = find_coreldraw() {
        editors.push(SvgEditor {
            id: "coreldraw".to_string(),
            name: "CorelDRAW".to_string(),
            icon_text: "📐".to_string(),
            executable: path,
        });
    }

    // 4. Affinity Designer
    if let Some(path) = find_affinity() {
        editors.push(SvgEditor {
            id: "affinity".to_string(),
            name: "Affinity".to_string(),
            icon_text: "✨".to_string(),
            executable: path,
        });
    }

    // 5. VS Code (for code view / editing)
    if let Some(path) = find_vscode() {
        editors.push(SvgEditor {
            id: "vscode".to_string(),
            name: "VS Code".to_string(),
            icon_text: "💻".to_string(),
            executable: path,
        });
    }

    editors
}

fn normalize_path<P: AsRef<Path>>(p: P) -> PathBuf {
    let path = p.as_ref();
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

pub fn open_in_editor<P: AsRef<Path>>(editor: &SvgEditor, file_path: P) -> Result<(), String> {
    let path = normalize_path(file_path);
    if !path.is_file() {
        return Err(format!("File not found: {}", path.display()));
    }
    let mut cmd = Command::new(&editor.executable);
    cmd.arg(&path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let is_script = editor
            .executable
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"));
        if is_script {
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
    }
    cmd.spawn()
        .map_err(|e| format!("Failed to launch {}: {}", editor.name, e))?;
    Ok(())
}

pub fn open_in_system_default<P: AsRef<Path>>(file_path: P) -> Result<(), String> {
    let path = normalize_path(file_path);
    if !path.is_file() {
        return Err(format!("File not found: {}", path.display()));
    }
    open::that(&path).map_err(|e| format!("Failed to open with system default: {}", e))
}

#[cfg(unix)]
fn is_executable_file(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    p.is_file()
        && std::fs::metadata(p)
            .map(|m| m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
}

#[cfg(not(unix))]
fn is_executable_file(p: &Path) -> bool {
    p.is_file()
}

fn check_path(p: PathBuf) -> Option<PathBuf> {
    if is_executable_file(&p) {
        Some(p)
    } else {
        None
    }
}

fn find_in_path(binary_name: &str) -> Option<PathBuf> {
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            #[cfg(windows)]
            {
                // Skip extensionless Unix/WSL wrapper scripts (e.g. VS Code's `bin/code`)
                // which fail with ERROR_BAD_EXE_FORMAT when spawned directly on Windows.
                let candidate_exe = dir.join(format!("{}.exe", binary_name));
                if is_executable_file(&candidate_exe) {
                    return Some(candidate_exe);
                }
                let candidate_cmd = dir.join(format!("{}.cmd", binary_name));
                if is_executable_file(&candidate_cmd) {
                    return Some(candidate_cmd);
                }
            }
            #[cfg(not(windows))]
            {
                let candidate = dir.join(binary_name);
                if is_executable_file(&candidate) {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

fn find_inkscape() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let candidates = [
            r"C:\Program Files\Inkscape\bin\inkscape.exe",
            r"C:\Program Files\Inkscape\inkscape.exe",
            r"C:\Program Files (x86)\Inkscape\bin\inkscape.exe",
            r"C:\Program Files (x86)\Inkscape\inkscape.exe",
        ];
        for c in candidates {
            if let Some(p) = check_path(PathBuf::from(c)) {
                return Some(p);
            }
        }

        if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
            let p = PathBuf::from(&local_app_data)
                .join("Programs")
                .join("Inkscape")
                .join("bin")
                .join("inkscape.exe");
            if let Some(found) = check_path(p) {
                return Some(found);
            }
        }
    }

    #[cfg(unix)]
    {
        let unix_candidates = [
            "/usr/bin/inkscape",
            "/usr/local/bin/inkscape",
            "/app/bin/inkscape",
            "/snap/bin/inkscape",
        ];
        for c in unix_candidates {
            if let Some(p) = check_path(PathBuf::from(c)) {
                return Some(p);
            }
        }
    }

    find_in_path("inkscape")
}

fn find_illustrator() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let adobe_root = Path::new(r"C:\Program Files\Adobe");
        if adobe_root.is_dir() {
            if let Ok(entries) = std::fs::read_dir(adobe_root) {
                let mut candidates: Vec<_> = entries
                    .flatten()
                    .filter_map(|entry| {
                        let dir_name = entry.file_name().to_string_lossy().to_string();
                        if !dir_name.starts_with("Adobe Illustrator") {
                            return None;
                        }
                        let candidate = entry
                            .path()
                            .join("Support Files")
                            .join("Contents")
                            .join("Windows")
                            .join("Illustrator.exe");
                        check_path(candidate).map(|p| (dir_name, p))
                    })
                    .collect();
                candidates.sort_by(|a, b| b.0.cmp(&a.0));
                if let Some((_, p)) = candidates.into_iter().next() {
                    return Some(p);
                }
            }
        }
    }

    find_in_path("illustrator")
}

fn find_coreldraw() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let corel_root = Path::new(r"C:\Program Files\Corel");
        if corel_root.is_dir() {
            if let Ok(entries) = std::fs::read_dir(corel_root) {
                let mut suites: Vec<_> = entries
                    .flatten()
                    .filter_map(|entry| {
                        let dir_name = entry.file_name().to_string_lossy().to_string();
                        dir_name
                            .starts_with("CorelDRAW Graphics Suite")
                            .then_some((dir_name, entry.path()))
                    })
                    .collect();
                suites.sort_by(|a, b| b.0.cmp(&a.0));

                for (_, suite_path) in suites {
                    let p1 = suite_path.join("Programs64").join("CorelDRW.exe");
                    if let Some(p) = check_path(p1) {
                        return Some(p);
                    }
                    // Check subdirectories like "27/Programs64/CorelDRW.exe" or "2024/Programs64/CorelDRW.exe"
                    if let Ok(sub_entries) = std::fs::read_dir(&suite_path) {
                        let mut subs: Vec<_> = sub_entries
                            .flatten()
                            .filter_map(|sub| {
                                let name = sub.file_name().to_string_lossy().to_string();
                                let p2 = sub.path().join("Programs64").join("CorelDRW.exe");
                                check_path(p2).map(|p| (name, p))
                            })
                            .collect();
                        subs.sort_by(|a, b| b.0.cmp(&a.0));
                        if let Some((_, p)) = subs.into_iter().next() {
                            return Some(p);
                        }
                    }
                }
            }
        }
    }

    find_in_path("coreldrw")
}

fn find_affinity() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let candidates = [
            r"C:\Program Files\Affinity\Designer 2\Designer.exe",
            r"C:\Program Files\Affinity\Designer\Designer.exe",
        ];
        for c in candidates {
            if let Some(p) = check_path(PathBuf::from(c)) {
                return Some(p);
            }
        }
    }

    None
}

fn find_vscode() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        if let Some(p) = check_path(PathBuf::from(
            r"C:\Program Files\Microsoft VS Code\Code.exe",
        )) {
            return Some(p);
        }

        if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
            let p = PathBuf::from(&local_app_data)
                .join("Programs")
                .join("Microsoft VS Code")
                .join("Code.exe");
            if let Some(found) = check_path(p) {
                return Some(found);
            }
        }

        if let Some(p) = check_path(PathBuf::from(
            r"C:\Program Files\Microsoft VS Code\bin\code.cmd",
        )) {
            return Some(p);
        }
    }

    if let Some(p) = find_in_path("code") {
        return Some(p);
    }

    None
}
