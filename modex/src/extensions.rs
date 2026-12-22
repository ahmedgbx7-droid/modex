//! Native extensions with the Dibs C ABI.

use std::ffi::CStr;
use std::ffi::CString;
use std::ffi::c_char;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::process::Command;

type TextFn = unsafe extern "C" fn() -> *const c_char;
type ExecFn = unsafe extern "C" fn(*const c_char) -> *const c_char;

pub struct Extension {
    pub file: String,
    pub name: String,
    pub description: String,
    exec: ExecFn,
}

/// `$CODEX_HOME/modex`, defaulting to `~/.codex/modex`.
fn base_dir() -> PathBuf {
    std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".codex")
        })
        .join("modex")
}

pub fn dir() -> PathBuf {
    base_dir().join("extensions")
}

fn valid(file: &str) -> bool {
    !file.is_empty()
        && file
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn newer(source: &Path, output: &Path) -> bool {
    match (std::fs::metadata(source).and_then(|m| m.modified()), std::fs::metadata(output).and_then(|m| m.modified())) {
        (Ok(src), Ok(dst)) => src > dst,
        (Ok(_), Err(_)) => true,
        _ => false,
    }
}

/// Compile extension sources before the loader scans libraries. A failed build
/// leaves the previous `.so` in place, so one bad edit does not break Modex.
fn compile_sources() {
    let folder = dir();
    let Ok(entries) = std::fs::read_dir(&folder) else { return };
    for entry in entries.flatten() {
        let source = entry.path();
        if source.extension().and_then(|x| x.to_str()) != Some("cpp") { continue; }
        let Some(stem) = source.file_stem().and_then(|x| x.to_str()) else { continue };
        if !valid(stem) { continue; }
        let output = folder.join(format!("{stem}.so"));
        if output.exists() && !newer(&source, &output) { continue; }

        let temporary = folder.join(format!(".{stem}.so.tmp"));
        let result = Command::new("clang++")
            .args(["-std=c++17", "-shared", "-fPIC", "-O2"])
            .arg(&source)
            .arg("-o")
            .arg(&temporary)
            .output();
        match result {
            Ok(result) if result.status.success() => {
                if let Err(err) = std::fs::rename(&temporary, &output) {
                    eprintln!("[Modex] cannot install {stem}.so: {err}");
                } else {
                    eprintln!("[Modex] compiled extension: {stem}");
                }
            }
            Ok(result) => {
                let _ = std::fs::remove_file(&temporary);
                let detail = String::from_utf8_lossy(&result.stderr);
                eprintln!("[Modex] failed to compile {stem}.cpp:\n{detail}");
            }
            Err(err) => eprintln!("[Modex] cannot run clang++ for {stem}.cpp: {err}"),
        }
    }
}

/// Every `<name>.so` in the extensions folder, compiling newer sources first.
pub fn available() -> Vec<String> {
    compile_sources();
    let mut files: Vec<String> = std::fs::read_dir(dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            name.strip_suffix(".so").map(str::to_string)
        })
        .filter(|name| valid(name))
        .collect();
    files.sort();
    files
}

pub fn enabled() -> Vec<String> {
    std::fs::read_to_string(base_dir().join("enabled"))
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|line| valid(line))
        .map(str::to_string)
        .collect()
}

pub fn set_enabled(file: &str, on: bool) -> Result<(), String> {
    if !available().iter().any(|name| name == file) {
        return Err(format!("no extension named {file} in {}", dir().display()));
    }
    let mut list = enabled();
    list.retain(|name| name != file);
    if on { list.push(file.to_string()); }
    std::fs::write(base_dir().join("enabled"), list.join("\n")).map_err(|err| err.to_string())
}

/// Loads enabled extensions after compiling any new or changed source files.
pub fn load_enabled() -> Vec<Extension> {
    let available = available();
    enabled()
        .into_iter()
        .filter(|file| available.contains(file))
        .filter_map(|file| load(file).ok())
        .collect()
}

fn load(file: String) -> Result<Extension, String> {
    let path = dir().join(format!("{file}.so"));
    let path = CString::new(path.into_os_string().into_encoded_bytes()).map_err(|e| e.to_string())?;
    let handle = unsafe { libc::dlopen(path.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
    if handle.is_null() { return Err(format!("{file}: cannot load")); }
    let symbol = |name: &CStr| -> Result<*mut c_void, String> {
        let pointer = unsafe { libc::dlsym(handle, name.as_ptr()) };
        if pointer.is_null() { Err(format!("{file}: missing {name:?}")) } else { Ok(pointer) }
    };
    let name = symbol(c"dibs_extension_name")?;
    let description = symbol(c"dibs_extension_desc")?;
    let exec = symbol(c"dibs_extension_exec")?;
    let (name, description, exec) = unsafe {
        (
            std::mem::transmute::<*mut c_void, TextFn>(name),
            std::mem::transmute::<*mut c_void, TextFn>(description),
            std::mem::transmute::<*mut c_void, ExecFn>(exec),
        )
    };
    let (name, description) = unsafe { (text(name()), text(description())) };
    Ok(Extension { file, name, description, exec })
}

unsafe fn text(pointer: *const c_char) -> String {
    if pointer.is_null() { String::new() }
    else { unsafe { CStr::from_ptr(pointer) }.to_string_lossy().into_owned() }
}

impl Extension {
    pub fn call(&self, arguments: &str) -> Result<String, String> {
        let arguments = CString::new(arguments).map_err(|err| err.to_string())?;
        Ok(unsafe { text((self.exec)(arguments.as_ptr())) })
    }
}
