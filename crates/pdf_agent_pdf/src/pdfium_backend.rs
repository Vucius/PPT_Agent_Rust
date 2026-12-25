use pdfium_render::prelude::*;
use std::path::{Path, PathBuf};

fn candidate_pdfium_paths() -> Vec<PathBuf> {
    let mut candidates = Vec::new();

    if let Ok(env_path) = std::env::var("PDFIUM_DYNAMIC_LIB_PATH") {
        let trimmed = env_path.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            if p.is_dir() {
                candidates.push(Pdfium::pdfium_platform_library_name_at_path(&p));
            } else {
                candidates.push(p);
            }
        }
    }

    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            candidates.push(Pdfium::pdfium_platform_library_name_at_path(exe_dir));
        }
    }

    candidates.push(Pdfium::pdfium_platform_library_name_at_path(Path::new("./")));

    if let Some(app_lib_dir) = platform_app_lib_dir() {
        candidates.push(Pdfium::pdfium_platform_library_name_at_path(&app_lib_dir));
    }

    #[cfg(target_os = "macos")]
    {
        candidates.push(Pdfium::pdfium_platform_library_name_at_path(Path::new(
            "/opt/homebrew/lib",
        )));
        candidates.push(Pdfium::pdfium_platform_library_name_at_path(Path::new(
            "/usr/local/lib",
        )));
    }

    candidates
}

fn platform_app_lib_dir() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME").map(|home| {
            PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("pdf-agent-rust")
                .join("lib")
        })
    }
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("LOCALAPPDATA")
            .or_else(|| std::env::var_os("APPDATA"))
            .map(|base| PathBuf::from(base).join("pdf-agent-rust").join("lib"))
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
            Some(PathBuf::from(xdg).join("pdf-agent-rust").join("lib"))
        } else {
            std::env::var_os("HOME").map(|home| {
                PathBuf::from(home)
                    .join(".local")
                    .join("share")
                    .join("pdf-agent-rust")
                    .join("lib")
            })
        }
    }
}

pub fn is_pdfium_available() -> bool {
    get_pdfium().is_ok()
}

pub fn get_pdfium() -> std::result::Result<Pdfium, String> {
    let mut errors = Vec::new();

    for path in candidate_pdfium_paths() {
        if path.exists() {
            match Pdfium::bind_to_library(&path) {
                Ok(bindings) => return Ok(Pdfium::new(bindings)),
                Err(e) => errors.push(format!("{}: {:?}", path.display(), e)),
            }
        }
    }

    match Pdfium::bind_to_system_library() {
        Ok(bindings) => Ok(Pdfium::new(bindings)),
        Err(system_err) => Err(format!(
            "Could not bind to PDFium. System error: {:?}. Tried candidates: {:?}",
            system_err, errors
        )),
    }
}
