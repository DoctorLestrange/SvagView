fn main() {
    slint_build::compile("ui/appwindow.slint").unwrap();

    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=resources/SvagView_Logo_Icon.ico");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let out_dir = std::env::var("OUT_DIR").unwrap();
        let res_path = format!("{}/app.res", out_dir);
        let rc_path = format!("{}/app.rc", out_dir);

        let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
        let ico_abs = format!(
            "{}/resources/SvagView_Logo_Icon.ico",
            manifest_dir.replace('\\', "/")
        );
        let rc_content = format!("1 ICON \"{}\"\n", ico_abs);
        std::fs::write(&rc_path, rc_content).unwrap();

        let rc_exe = find_windows_rc_exe().unwrap_or_else(|| std::path::PathBuf::from("rc.exe"));

        let status = std::process::Command::new(&rc_exe)
            .arg("/fo")
            .arg(&res_path)
            .arg(rc_path)
            .status();

        if let Ok(st) = status {
            if st.success() {
                println!("cargo:rustc-link-arg={}", res_path);
            } else {
                eprintln!("Warning: rc.exe failed with status {:?}", st);
            }
        } else if let Err(e) = status {
            eprintln!("Warning: Failed to execute rc.exe: {}", e);
        }
    }
}

fn find_windows_rc_exe() -> Option<std::path::PathBuf> {
    let kits_bin = std::path::Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    if kits_bin.is_dir() {
        let mut versions: Vec<_> = std::fs::read_dir(kits_bin)
            .ok()?
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().to_string();
                let candidate = e.path().join("x64").join("rc.exe");
                candidate.is_file().then_some((name, candidate))
            })
            .collect();
        versions.sort_by(|a, b| b.0.cmp(&a.0));
        if let Some((_, path)) = versions.into_iter().next() {
            return Some(path);
        }
    }
    None
}
