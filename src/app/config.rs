use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppConfig {
    pub is_light_mode: bool,
    pub bg_mode: u8,             // 0=checkerboard, 1=white, 2=black, 3=slate
    pub export_scale_preset: u8, // 1, 2, 4, 8
    pub export_bg_mode: u8,      // 0=transparent, 1=white, 2=black
    #[serde(default)]
    pub window_maximized: bool,
    #[serde(default)]
    pub window_x: Option<i32>,
    #[serde(default)]
    pub window_y: Option<i32>,
    #[serde(default)]
    pub window_width: Option<u32>,
    #[serde(default)]
    pub window_height: Option<u32>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            is_light_mode: true, // Default: Light mode
            bg_mode: 1,          // Default: White background
            export_scale_preset: 1,
            export_bg_mode: 0,
            window_maximized: false,
            window_x: None,
            window_y: None,
            window_width: None,
            window_height: None,
        }
    }
}

#[cfg(windows)]
fn virtual_screen_bounds() -> Option<(i32, i32, i32, i32)> {
    const SM_XVIRTUALSCREEN: i32 = 76;
    const SM_YVIRTUALSCREEN: i32 = 77;
    const SM_CXVIRTUALSCREEN: i32 = 78;
    const SM_CYVIRTUALSCREEN: i32 = 79;

    unsafe extern "system" {
        fn GetSystemMetrics(n_index: i32) -> i32;
    }

    let (vx, vy, vw, vh) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    if vw > 0 && vh > 0 {
        Some((vx, vy, vw, vh))
    } else {
        None
    }
}

pub fn get_config_path() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        if let Ok(app_data) = std::env::var("APPDATA") {
            if !app_data.is_empty() {
                let dir = PathBuf::from(app_data).join("SvagView");
                return Some(dir.join("settings.json"));
            }
        }
    }

    #[cfg(unix)]
    {
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
            let xdg_path = std::path::Path::new(&xdg);
            if !xdg.is_empty() && xdg_path.is_absolute() {
                return Some(xdg_path.join("svagview").join("settings.json"));
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            if !home.is_empty() {
                let dir = PathBuf::from(home).join(".config").join("svagview");
                return Some(dir.join("settings.json"));
            }
        }
    }

    // Generic fallback: current directory
    if let Ok(cwd) = std::env::current_dir() {
        return Some(cwd.join(".svagview_settings.json"));
    }

    None
}

impl AppConfig {
    /// Clamp and normalize preference fields loaded from disk or user edits.
    pub fn sanitize(&mut self) {
        if self.bg_mode > 3 {
            self.bg_mode = 1;
        }
        if !matches!(self.export_scale_preset, 1 | 2 | 4 | 8) {
            self.export_scale_preset = 1;
        }
        if self.export_bg_mode > 2 {
            self.export_bg_mode = 0;
        }
    }

    pub fn load() -> Self {
        if let Some(path) = get_config_path() {
            if path.is_file() {
                if let Ok(data) = std::fs::read_to_string(&path) {
                    if let Ok(mut cfg) = serde_json::from_str::<AppConfig>(&data) {
                        cfg.sanitize();
                        return cfg;
                    }
                }
            }
        }
        Self::default()
    }

    pub fn save(&self) -> Result<(), String> {
        let Some(path) = get_config_path() else {
            return Err("Cannot determine configuration directory".to_string());
        };
        self.save_to_path(&path)
    }

    /// Persist config atomically via a sibling temp file + rename so crashes never corrupt settings.
    pub fn save_to_path(&self, path: &std::path::Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| {
                    format!(
                        "Failed to create config directory '{}': {}",
                        parent.display(),
                        e
                    )
                })?;
            }
        }

        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Serialization error: {}", e))?;

        let tmp_name = format!(
            "{}.tmp.{}",
            path.file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "settings.json".to_string()),
            std::process::id()
        );
        let tmp_path = path.with_file_name(tmp_name);

        std::fs::write(&tmp_path, json).map_err(|e| {
            format!(
                "Failed to write temp config file '{}': {}",
                tmp_path.display(),
                e
            )
        })?;

        if let Err(rename_err) = std::fs::rename(&tmp_path, path) {
            // Clean up temp file if atomic rename fails (e.g. restrictive filesystem)
            let _ = std::fs::remove_file(&tmp_path);
            return Err(format!(
                "Failed to replace config file '{}': {}",
                path.display(),
                rename_err
            ));
        }

        Ok(())
    }

    /// Check whether a captured window size is plausible (ignores minimized 0x0 or extreme garbage).
    pub fn is_valid_window_size(width: u32, height: u32) -> bool {
        (320..=16384).contains(&width) && (240..=16384).contains(&height)
    }

    /// Check whether a captured outer window position is plausible (ignores Win32 -32000 minimized sentinels).
    pub fn is_valid_window_position(x: i32, y: i32) -> bool {
        (-10_000..=30_000).contains(&x) && (-10_000..=30_000).contains(&y)
    }

    /// Check whether the window's title bar / top region overlaps the active virtual desktop bounds.
    #[cfg_attr(not(windows), allow(dead_code))]
    #[allow(clippy::too_many_arguments)]
    pub fn is_rect_visible_in_virtual_screen(
        x: i32,
        y: i32,
        width: u32,
        height: u32,
        vx: i32,
        vy: i32,
        vw: i32,
        vh: i32,
    ) -> bool {
        if vw <= 0 || vh <= 0 {
            return true;
        }
        let w = width as i64;
        let h = height as i64;
        let left = x as i64;
        let top = y as i64;
        let right = left + w;
        let bottom = top + h;
        let vx_l = vx as i64;
        let vx_r = vx_l + vw as i64;
        let vy_t = vy as i64;
        let vy_b = vy_t + vh as i64;

        let min_x_overlap = 64i64.min(w);
        let horiz_overlap = right.min(vx_r) - left.max(vx_l);
        horiz_overlap >= min_x_overlap && top >= vy_t - 16 && top <= vy_b - 48 && bottom > vy_t + 40
    }

    /// Update stored windowed (non-maximized/non-minimized/non-fullscreen) geometry if valid.
    pub fn update_normal_window_geometry(&mut self, x: i32, y: i32, width: u32, height: u32) {
        if Self::is_valid_window_size(width, height) {
            self.window_width = Some(width);
            self.window_height = Some(height);
        }
        if Self::is_valid_window_position(x, y) {
            self.window_x = Some(x);
            self.window_y = Some(y);
        }
    }

    /// Return sanitized saved windowed size, clamped to the current virtual desktop if known.
    pub fn restored_window_size(&self) -> Option<(u32, u32)> {
        let (w, h) = (self.window_width?, self.window_height?);
        if !Self::is_valid_window_size(w, h) {
            return None;
        }
        #[cfg(windows)]
        if let Some((_, _, vw, vh)) = virtual_screen_bounds() {
            return Some((w.min(vw as u32), h.min(vh as u32)));
        }
        Some((w, h))
    }

    /// Return sanitized saved outer position if it lies visibly on the current desktop.
    pub fn restored_window_position(&self) -> Option<(i32, i32)> {
        let (x, y) = (self.window_x?, self.window_y?);
        if !Self::is_valid_window_position(x, y) {
            return None;
        }
        let (w, h) = self.restored_window_size().unwrap_or((1240, 820));
        #[cfg(windows)]
        if let Some((vx, vy, vw, vh)) = virtual_screen_bounds() {
            if !Self::is_rect_visible_in_virtual_screen(x, y, w, h, vx, vy, vw, vh) {
                return None;
            }
        }
        let _ = (w, h);
        Some((x, y))
    }
}
