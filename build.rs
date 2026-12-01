use std::{env, fs, io, path::PathBuf};

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let bin_dir = manifest_dir.join("assets").join("syncthing-binary");
    fs::create_dir_all(&bin_dir).unwrap();

    let binary_path = bin_dir.join("syncthing");
    let version_path = bin_dir.join(".version");

    let version = latest_syncthing_version();

    // Skip download if correct version already present
    if binary_path.exists() {
        if let Ok(v) = fs::read_to_string(&version_path) {
            if v.trim() == version {
                println!("cargo:rustc-env=BUNDLED_SYNCTHING={}", binary_path.display());
                println!("cargo:rerun-if-changed=build.rs");
                return;
            }
        }
    }

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap();
    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap();

    let (os_str, arch_str) = match (target_os.as_str(), target_arch.as_str()) {
        ("macos", "aarch64") => ("macos", "arm64"),
        ("macos", "x86_64") => ("macos", "amd64"),
        ("linux", "aarch64") => ("linux", "arm64"),
        ("linux", "x86_64") => ("linux", "amd64"),
        (os, arch) => panic!("Unsupported target: {os}-{arch}"),
    };

    // macOS releases use .zip; Linux uses .tar.gz
    let (ext, use_zip) = match target_os.as_str() {
        "macos" => ("zip", true),
        _ => ("tar.gz", false),
    };

    let filename = format!("syncthing-{os_str}-{arch_str}-v{version}.{ext}");
    let url = format!(
        "https://github.com/syncthing/syncthing/releases/download/v{version}/{filename}"
    );

    eprintln!("build.rs: downloading syncthing {version} from GitHub...");

    let resp = ureq::get(&url)
        .set("User-Agent", "syncthing-native-build/0.1")
        .call()
        .unwrap_or_else(|e| panic!("failed to download syncthing from {url}: {e}"));

    let archive_path = bin_dir.join(format!("syncthing.{ext}"));
    {
        let mut f = fs::File::create(&archive_path).unwrap();
        let mut reader = resp.into_reader();
        io::copy(&mut reader, &mut f).unwrap();
    }

    // Binary name inside the archive
    let inner_name = format!("syncthing-{os_str}-{arch_str}-v{version}/syncthing");

    if use_zip {
        extract_from_zip(&archive_path, &inner_name, &binary_path);
    } else {
        extract_from_targz(&archive_path, &inner_name, &binary_path);
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&binary_path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fs::remove_file(&archive_path).ok();
    fs::write(&version_path, &version).unwrap();

    println!("cargo:rustc-env=BUNDLED_SYNCTHING={}", binary_path.display());
    println!("cargo:rerun-if-changed=build.rs");
}

fn latest_syncthing_version() -> String {
    // Try GitHub API; fall back to a known good version
    let result = ureq::get("https://api.github.com/repos/syncthing/syncthing/releases/latest")
        .set("User-Agent", "syncthing-native-build/0.1")
        .call();

    match result {
        Ok(resp) => {
            let json: serde_json::Value = resp.into_json().unwrap_or(serde_json::Value::Null);
            if let Some(tag) = json.get("tag_name").and_then(|v| v.as_str()) {
                // tag is like "v1.28.0", strip the leading 'v'
                return tag.trim_start_matches('v').to_string();
            }
            eprintln!("build.rs: could not parse GitHub release tag, using fallback version");
            "1.27.12".to_string()
        }
        Err(e) => {
            eprintln!("build.rs: GitHub API request failed ({e}), using fallback version");
            "1.27.12".to_string()
        }
    }
}

fn extract_from_zip(archive: &std::path::Path, inner_name: &str, out: &std::path::Path) {
    let f = fs::File::open(archive).unwrap();
    let mut zip = zip::ZipArchive::new(f).unwrap();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).unwrap();
        if entry.name() == inner_name {
            let mut dest = fs::File::create(out).unwrap();
            io::copy(&mut entry, &mut dest).unwrap();
            return;
        }
    }
    panic!("syncthing binary not found inside zip at '{inner_name}'");
}

fn extract_from_targz(archive: &std::path::Path, inner_name: &str, out: &std::path::Path) {
    let f = fs::File::open(archive).unwrap();
    let dec = flate2::read::GzDecoder::new(f);
    let mut tar = tar::Archive::new(dec);
    for entry in tar.entries().unwrap() {
        let mut entry = entry.unwrap();
        let path = entry.path().unwrap().to_path_buf();
        if path.to_str().map(|s| s == inner_name).unwrap_or(false) {
            entry.unpack(out).unwrap();
            return;
        }
    }
    panic!("syncthing binary not found inside tar.gz at '{inner_name}'");
}
