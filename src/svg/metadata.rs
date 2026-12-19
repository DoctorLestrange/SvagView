use resvg::usvg::{self, Node, Tree};
use std::path::Path;

#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
pub struct SvgMetadata {
    pub file_name: String,
    pub file_path: String,
    pub file_size_bytes: u64,
    pub file_size_formatted: String,
    pub width: f32,
    pub height: f32,
    pub aspect_ratio: f32,
    pub view_box: String,
    pub path_count: usize,
    pub group_count: usize,
    pub text_count: usize,
    pub image_count: usize,
    pub gradient_count: usize,
    pub clip_path_count: usize,
    pub mask_count: usize,
    pub filter_count: usize,
}

impl SvgMetadata {
    pub fn from_tree_and_file(tree: &Tree, raw_svg: &[u8], path: Option<&Path>) -> Self {
        let size = tree.size();
        let width = size.width();
        let height = size.height();
        let aspect_ratio = if height > 0.0 && height.is_finite() && width.is_finite() {
            width / height
        } else {
            1.0
        };

        let file_name = path
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "Untitled.svg".to_string());

        let file_path = path
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();

        let file_size_bytes = path
            .and_then(|p| std::fs::metadata(p).ok())
            .map(|m| m.len())
            .unwrap_or(raw_svg.len() as u64);

        let file_size_formatted = format_bytes(file_size_bytes);

        let view_box =
            extract_view_box(raw_svg).unwrap_or_else(|| format!("0 0 {width:.0} {height:.0}"));

        let mut path_count = 0;
        let mut group_count = 0;
        let mut text_count = 0;
        let mut image_count = 0;

        count_nodes(
            tree.root(),
            &mut path_count,
            &mut group_count,
            &mut text_count,
            &mut image_count,
        );

        let gradient_count = tree.linear_gradients().len() + tree.radial_gradients().len();
        let clip_path_count = tree.clip_paths().len();
        let mask_count = tree.masks().len();
        let filter_count = tree.filters().len();

        SvgMetadata {
            file_name,
            file_path,
            file_size_bytes,
            file_size_formatted,
            width,
            height,
            aspect_ratio,
            view_box,
            path_count,
            group_count,
            text_count,
            image_count,
            gradient_count,
            clip_path_count,
            mask_count,
            filter_count,
        }
    }
}

fn count_nodes(
    group: &usvg::Group,
    paths: &mut usize,
    groups: &mut usize,
    texts: &mut usize,
    images: &mut usize,
) {
    for child in group.children() {
        match child {
            Node::Group(g) => {
                *groups += 1;
                count_nodes(g, paths, groups, texts, images);
            }
            Node::Path(_) => *paths += 1,
            Node::Image(_) => *images += 1,
            Node::Text(_) => *texts += 1,
        }
    }
}

fn format_bytes(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;

    if bytes >= GB {
        format!("{:.2} GB", bytes as f64 / GB as f64)
    } else if bytes >= MB {
        format!("{:.2} MB", bytes as f64 / MB as f64)
    } else if bytes >= KB {
        format!("{:.1} KB", bytes as f64 / KB as f64)
    } else {
        format!("{} B", bytes)
    }
}

pub fn extract_view_box(raw_svg: &[u8]) -> Option<String> {
    // Strip UTF-8 BOM if present and locate the root <svg ...> start tag while skipping
    // comments, processing instructions, CDATA sections, and DOCTYPE declarations.
    let mut b = raw_svg;
    if b.starts_with(b"\xEF\xBB\xBF") {
        b = &b[3..];
    }

    let mut i = 0;
    let mut found_svg_tag = false;
    while i < b.len() {
        if b[i..].starts_with(b"<!--") {
            if let Some(end) = b[i + 4..].windows(3).position(|w| w == b"-->") {
                i += 4 + end + 3;
                continue;
            }
            return None;
        }
        if b[i..].starts_with(b"<?") {
            if let Some(end) = b[i + 2..].windows(2).position(|w| w == b"?>") {
                i += 2 + end + 2;
                continue;
            }
            return None;
        }
        if b[i..].starts_with(b"<![CDATA[") {
            if let Some(end) = b[i + 9..].windows(3).position(|w| w == b"]]>") {
                i += 9 + end + 3;
                continue;
            }
            return None;
        }
        if b[i..].starts_with(b"<!") {
            i += 2;
            let mut quote: Option<u8> = None;
            let mut bracket_depth: usize = 0;
            while i < b.len() {
                let ch = b[i];
                i += 1;
                if let Some(q) = quote {
                    if ch == q {
                        quote = None;
                    }
                } else if ch == b'"' || ch == b'\'' {
                    quote = Some(ch);
                } else if ch == b'[' {
                    bracket_depth += 1;
                } else if ch == b']' {
                    bracket_depth = bracket_depth.saturating_sub(1);
                } else if ch == b'>' && bracket_depth == 0 {
                    break;
                }
            }
            continue;
        }
        if b.get(i..i + 4)
            .is_some_and(|s| s.eq_ignore_ascii_case(b"<svg"))
        {
            let next = b.get(i + 4).copied();
            if next.is_some_and(|c| c.is_ascii_whitespace() || c == b'>' || c == b'/') {
                i += 4;
                found_svg_tag = true;
                break;
            }
        }
        i += 1;
    }

    if !found_svg_tag {
        return None;
    }

    // Parse attributes inside the opening <svg ...> tag safely on ASCII boundaries.
    while i < b.len() {
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= b.len() || b[i] == b'>' {
            break;
        }
        if b[i] == b'/' {
            i += 1;
            continue;
        }

        let name_start = i;
        while i < b.len()
            && !b[i].is_ascii_whitespace()
            && b[i] != b'='
            && b[i] != b'>'
            && b[i] != b'/'
        {
            i += 1;
        }
        let attr_name = &b[name_start..i];

        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if b.get(i) != Some(&b'=') {
            continue;
        }
        i += 1;

        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= b.len() {
            break;
        }

        let val_bytes = if b[i] == b'"' || b[i] == b'\'' {
            let quote = b[i];
            i += 1;
            let val_start = i;
            while i < b.len() && b[i] != quote {
                i += 1;
            }
            if i >= b.len() {
                return None;
            }
            let slice = &b[val_start..i];
            i += 1;
            slice
        } else {
            let val_start = i;
            while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'>' && b[i] != b'/' {
                i += 1;
            }
            &b[val_start..i]
        };

        if attr_name.eq_ignore_ascii_case(b"viewbox") {
            return std::str::from_utf8(val_bytes)
                .ok()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
        }
    }

    None
}
