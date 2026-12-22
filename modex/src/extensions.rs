//! Native extensions with the Dibs C ABI:
//! `dibs_extension_name`, `dibs_extension_desc` and `dibs_extension_exec`.
//!
//! An extension runs inside Modex with all of its permissions, so nothing is
//! loaded until the user enables it by name.

use std::ffi::CStr;
use std::ffi::CString;
use std::ffi::c_char;
use std::ffi::c_void;
use std::path::PathBuf;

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

/// Every `<name>.so` in the extensions folder, without loading any of them.
pub fn available() -> Vec<String> {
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
    if on {
        list.push(file.to_string());
    }
    std::fs::write(base_dir().join("enabled"), list.join("\n")).map_err(|err| err.to_string())
}

/// Loads the enabled extensions. Libraries stay loaded until Modex exits.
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
    // SAFETY: the path is a NUL-terminated string. Loading runs the library's
    // initializers, which the user accepted by enabling it.
    let handle = unsafe { libc::dlopen(path.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
    if handle.is_null() {
        return Err(format!("{file}: cannot load"));
    }
    let symbol = |name: &CStr| -> Result<*mut c_void, String> {
        // SAFETY: `handle` is a live library handle and `name` is NUL-terminated.
        let pointer = unsafe { libc::dlsym(handle, name.as_ptr()) };
        if pointer.is_null() {
            Err(format!("{file}: missing {name:?}"))
        } else {
            Ok(pointer)
        }
    };
    let name = symbol(c"dibs_extension_name")?;
    let description = symbol(c"dibs_extension_desc")?;
    let exec = symbol(c"dibs_extension_exec")?;
    // SAFETY: the Dibs extension ABI defines these three signatures.
    let (name, description, exec) = unsafe {
        (
            std::mem::transmute::<*mut c_void, TextFn>(name),
            std::mem::transmute::<*mut c_void, TextFn>(description),
            std::mem::transmute::<*mut c_void, ExecFn>(exec),
        )
    };
    // SAFETY: the ABI returns NUL-terminated strings owned by the library.
    let (name, description) = unsafe { (text(name()), text(description())) };
    Ok(Extension {
        file,
        name,
        description,
        exec,
    })
}

/// # Safety
/// `pointer` must be null or point to a NUL-terminated string.
unsafe fn text(pointer: *const c_char) -> String {
    if pointer.is_null() {
        String::new()
    } else {
        // SAFETY: guaranteed by the caller.
        unsafe { CStr::from_ptr(pointer) }
            .to_string_lossy()
            .into_owned()
    }
}

impl Extension {
    pub fn call(&self, arguments: &str) -> Result<String, String> {
        let arguments = CString::new(arguments).map_err(|err| err.to_string())?;
        // SAFETY: the ABI takes a NUL-terminated JSON string and returns one
        // owned by the library; it is copied before the next call.
        Ok(unsafe { text((self.exec)(arguments.as_ptr())) })
    }
}
