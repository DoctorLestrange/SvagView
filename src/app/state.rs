use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BackgroundStyle {
    Checkerboard = 0,
    White = 1,
    Black = 2,
    Custom = 3,
}

pub struct AppState {
    pub current_path: Option<PathBuf>,
    pub folder_files: Vec<PathBuf>,
    pub current_index: usize,
    pub zoom: f32,
    pub pan_x: f32,
    pub pan_y: f32,
    pub bg_style: BackgroundStyle,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            current_path: None,
            folder_files: Vec::new(),
            current_index: 0,
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            bg_style: BackgroundStyle::White,
        }
    }
}

fn normalize_app_path(path: PathBuf) -> PathBuf {
    std::path::absolute(&path).unwrap_or(path)
}

fn paths_equal(a: &Path, b: &Path) -> bool {
    #[cfg(windows)]
    {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    }
    #[cfg(not(windows))]
    {
        a == b
    }
}

fn percent_decode_bytes(input: &str) -> Vec<u8> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    out
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Convert a CLI argument (plain path or `file://` URI from Linux desktop launchers) into a `PathBuf`.
pub fn parse_launch_arg(arg: &str) -> PathBuf {
    let trimmed = arg.trim();
    if let Some(rest) = trimmed
        .strip_prefix("file://")
        .or_else(|| trimmed.strip_prefix("FILE://"))
    {
        let without_host = rest.strip_prefix("localhost").unwrap_or(rest);
        let decoded_bytes = percent_decode_bytes(without_host);
        if let Ok(mut decoded) = String::from_utf8(decoded_bytes) {
            // Strip leading slash before Windows drive letter (e.g. "/C:/path/file.svg" -> "C:/path/file.svg")
            let b = decoded.as_bytes();
            if b.len() >= 3 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b':' {
                decoded.remove(0);
            }
            return PathBuf::from(decoded);
        }
    }
    PathBuf::from(arg)
}

impl AppState {
    pub fn set_current_file(&mut self, path: PathBuf) {
        let path = normalize_app_path(path);
        if let Some(parent) = path.parent() {
            let dir = if parent.as_os_str().is_empty() {
                Path::new(".")
            } else {
                parent
            };
            self.refresh_folder(dir, Some(&path));
        } else {
            self.folder_files = vec![path.clone()];
            self.current_index = 0;
        }
        self.current_path = Some(path);
        self.reset_pan();
    }

    pub fn refresh_folder(&mut self, dir: &Path, target: Option<&Path>) {
        let dir = if dir.as_os_str().is_empty() {
            Path::new(".")
        } else {
            dir
        };
        let mut svg_files = Vec::new();
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() {
                    if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
                        let ext_lower = ext.to_lowercase();
                        if ext_lower == "svg" || ext_lower == "svgz" {
                            svg_files.push(normalize_app_path(p));
                        }
                    }
                }
            }
        }

        // Sort alphabetically case-insensitively
        svg_files.sort_by(|a, b| {
            a.to_string_lossy()
                .to_lowercase()
                .cmp(&b.to_string_lossy().to_lowercase())
        });

        if let Some(t) = target {
            let t_norm = normalize_app_path(t.to_path_buf());
            self.current_index = svg_files
                .iter()
                .position(|p| paths_equal(p, &t_norm))
                .unwrap_or(0);
        } else if self.current_index >= svg_files.len() {
            self.current_index = 0;
        }

        self.folder_files = svg_files;
    }

    fn refresh_current_folder(&mut self) -> bool {
        let Some(cur) = self.current_path.clone() else {
            return !self.folder_files.is_empty();
        };
        let Some(parent) = cur.parent() else {
            return !self.folder_files.is_empty();
        };
        let dir = if parent.as_os_str().is_empty() {
            Path::new(".")
        } else {
            parent
        };
        self.refresh_folder(dir, Some(&cur));
        let cur_norm = normalize_app_path(cur);
        self.folder_files.iter().any(|p| paths_equal(p, &cur_norm))
    }

    pub fn next_file(&mut self) -> Option<PathBuf> {
        let cur_present = self.refresh_current_folder();
        if self.folder_files.is_empty() {
            return None;
        }

        let total = self.folder_files.len();
        let start = if cur_present {
            (self.current_index + 1) % total
        } else {
            // Current file was deleted from disk; land on the first remaining file
            // instead of skipping index 0.
            0
        };
        for offset in 0..total {
            let idx = (start + offset) % total;
            let candidate = &self.folder_files[idx];
            if candidate.is_file() {
                self.current_index = idx;
                let path = candidate.clone();
                self.current_path = Some(path.clone());
                self.reset_pan();
                return Some(path);
            }
        }
        None
    }

    pub fn prev_file(&mut self) -> Option<PathBuf> {
        let cur_present = self.refresh_current_folder();
        if self.folder_files.is_empty() {
            return None;
        }

        let total = self.folder_files.len();
        let start = if cur_present {
            if self.current_index == 0 {
                total - 1
            } else {
                self.current_index - 1
            }
        } else {
            total - 1
        };
        for offset in 0..total {
            let idx = (start + total - offset) % total;
            let candidate = &self.folder_files[idx];
            if candidate.is_file() {
                self.current_index = idx;
                let path = candidate.clone();
                self.current_path = Some(path.clone());
                self.reset_pan();
                return Some(path);
            }
        }
        None
    }

    pub fn first_file(&mut self) -> Option<PathBuf> {
        let _ = self.refresh_current_folder();
        if self.folder_files.is_empty() {
            return None;
        }

        for (idx, candidate) in self.folder_files.iter().enumerate() {
            if candidate.is_file() {
                self.current_index = idx;
                let path = candidate.clone();
                self.current_path = Some(path.clone());
                self.reset_pan();
                return Some(path);
            }
        }
        None
    }

    pub fn last_file(&mut self) -> Option<PathBuf> {
        let _ = self.refresh_current_folder();
        if self.folder_files.is_empty() {
            return None;
        }

        for (idx, candidate) in self.folder_files.iter().enumerate().rev() {
            if candidate.is_file() {
                self.current_index = idx;
                let path = candidate.clone();
                self.current_path = Some(path.clone());
                self.reset_pan();
                return Some(path);
            }
        }
        None
    }

    pub fn reset_pan(&mut self) {
        self.pan_x = 0.0;
        self.pan_y = 0.0;
    }

    #[allow(dead_code)]
    pub fn zoom_in(&mut self) {
        let cur = if self.zoom.is_finite() && self.zoom > 0.0 {
            self.zoom
        } else {
            1.0
        };
        self.zoom = (cur * 1.25).clamp(0.01, 500.0);
    }

    #[allow(dead_code)]
    pub fn zoom_out(&mut self) {
        let cur = if self.zoom.is_finite() && self.zoom > 0.0 {
            self.zoom
        } else {
            1.0
        };
        self.zoom = (cur / 1.25).clamp(0.01, 500.0);
    }

    pub fn set_zoom(&mut self, val: f32) {
        let v = if val.is_finite() && val > 0.0 {
            val
        } else {
            1.0
        };
        self.zoom = v.clamp(0.01, 500.0);
    }

    pub fn fit_to_window(&mut self, view_w: f32, view_h: f32, svg_w: f32, svg_h: f32) -> f32 {
        if view_w <= 0.0
            || view_h <= 0.0
            || svg_w <= 0.0
            || svg_h <= 0.0
            || !view_w.is_finite()
            || !view_h.is_finite()
            || !svg_w.is_finite()
            || !svg_h.is_finite()
        {
            self.zoom = 1.0;
            self.reset_pan();
            return 1.0;
        }

        // Add 32px padding around image for breathing room
        let pad_w = (view_w - 32.0).max(10.0);
        let pad_h = (view_h - 32.0).max(10.0);

        let scale_x = pad_w / svg_w;
        let scale_y = pad_h / svg_h;
        let scale = scale_x.min(scale_y);

        let clamped = if scale.is_finite() && scale > 0.0 {
            scale.clamp(0.01, 500.0)
        } else {
            1.0
        };

        self.zoom = clamped;
        self.reset_pan();
        clamped
    }

    pub fn current_file_info(&self) -> (usize, usize) {
        if self.folder_files.is_empty() {
            (0, 0)
        } else {
            let clamped = self.current_index.min(self.folder_files.len() - 1);
            (clamped + 1, self.folder_files.len())
        }
    }
}
