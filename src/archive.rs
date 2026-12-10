//! Archive engine: ZIP (read/write), 7-Zip (read), TAR/GZ (read), RAR (via
//! the UnRAR tool shipped with WinRAR when present).

use crate::util;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use zip::write::SimpleFileOptions;
use zip::{AesMode, CompressionMethod, ZipArchive, ZipWriter};

pub const PASSWORD_REQUIRED: &str = "__PASSWORD_REQUIRED__";
pub const WRONG_PASSWORD: &str = "__WRONG_PASSWORD__";
pub const CANCELLED: &str = "__CANCELLED__";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ArchKind {
    Zip,
    SevenZ,
    Rar,
    Tar,
    TarGz,
    Gz,
}

impl ArchKind {
    pub fn label(self) -> &'static str {
        match self {
            ArchKind::Zip => "ZIP",
            ArchKind::SevenZ => "7Z",
            ArchKind::Rar => "RAR",
            ArchKind::Tar => "TAR",
            ArchKind::TarGz => "TAR.GZ",
            ArchKind::Gz => "GZ",
        }
    }
    pub fn extension(self) -> &'static str {
        match self {
            ArchKind::Zip => "zip",
            ArchKind::SevenZ => "7z",
            ArchKind::Rar => "rar",
            ArchKind::Tar => "tar",
            ArchKind::TarGz => "tar.gz",
            ArchKind::Gz => "gz",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Entry {
    pub name: String,
    /// Full path inside the archive.
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub packed: u64,
    pub modified: String,
    pub crc: String,
    pub method: String,
}

#[derive(Default)]
pub struct Listing {
    pub entries: Vec<Entry>,
    pub comment: String,
}

pub struct Progress {
    pub total: AtomicU64,
    pub pos: AtomicU64,
    pub cancel: AtomicBool,
    pub text: Mutex<String>,
}

impl Progress {
    pub fn new(total: u64) -> Arc<Self> {
        Arc::new(Progress {
            total: AtomicU64::new(total),
            pos: AtomicU64::new(0),
            cancel: AtomicBool::new(false),
            text: Mutex::new(String::new()),
        })
    }
    pub fn set_total(&self, total: u64) {
        self.total.store(total, Ordering::Relaxed);
    }
    pub fn total(&self) -> u64 {
        self.total.load(Ordering::Relaxed)
    }
    pub fn pos(&self) -> u64 {
        self.pos.load(Ordering::Relaxed)
    }
    pub fn add(&self, n: u64) {
        self.pos.fetch_add(n, Ordering::Relaxed);
    }
    pub fn set_text(&self, s: &str) {
        if let Ok(mut t) = self.text.lock() {
            *t = s.to_string();
        }
    }
    pub fn text(&self) -> String {
        self.text.lock().map(|t| t.clone()).unwrap_or_default()
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

pub fn detect(path: &Path) -> Option<ArchKind> {
    let name = path.file_name()?.to_string_lossy().to_lowercase();
    if name.ends_with(".tar.gz") || name.ends_with(".tgz") || name.ends_with(".tar.bz2") {
        return Some(ArchKind::TarGz);
    }
    if name.ends_with(".tar") {
        return Some(ArchKind::Tar);
    }
    if name.ends_with(".gz") {
        return Some(ArchKind::Gz);
    }
    match name.rsplit('.').next()? {
        "zip" => Some(ArchKind::Zip),
        "7z" => Some(ArchKind::SevenZ),
        "rar" => Some(ArchKind::Rar),
        "tar" => Some(ArchKind::Tar),
        "gz" => Some(ArchKind::Gz),
        _ => None,
    }
}

pub fn is_archive(path: &Path) -> bool {
    detect(path).is_some()
}

fn method_name(m: CompressionMethod) -> String {
    let s = format!("{:?}", m);
    match s.as_str() {
        "Stored" => "Store",
        "Deflated" => "Deflate",
        "Aes" => "AES",
        "Bzip2" => "BZip2",
        "Zstd" => "Zstd",
        "Lzma" => "LZMA",
        other => other,
    }
    .to_string()
}

/// Maps the zip crate's password failures onto the sentinel strings the UI
/// reacts to (it prompts for a password on PASSWORD_REQUIRED and retries on
/// WRONG_PASSWORD).
fn zip_password_error(e: &zip::result::ZipError) -> Option<String> {
    match e {
        zip::result::ZipError::InvalidPassword => return Some(WRONG_PASSWORD.to_string()),
        zip::result::ZipError::UnsupportedArchive(s) if s.contains("assword") => {
            return Some(PASSWORD_REQUIRED.to_string())
        }
        _ => {}
    }
    let s = e.to_string();
    if s.contains("Password required") || s.contains("password required") {
        Some(PASSWORD_REQUIRED.to_string())
    } else if s.contains("provided password is incorrect")
        || s.contains("Invalid password")
        || s.contains("invalid password")
    {
        Some(WRONG_PASSWORD.to_string())
    } else {
        None
    }
}

/// Reads through an entry, translating a wrong AES password (which surfaces as
/// an I/O error while decrypting) into the sentinel the UI understands.
fn zip_read_error(name: &str, e: std::io::Error) -> String {
    if e.to_string().contains("provided password is incorrect") {
        WRONG_PASSWORD.to_string()
    } else {
        format!("{}: {}", name, e)
    }
}

pub fn list(kind: ArchKind, path: &Path) -> Result<Listing, String> {
    match kind {
        ArchKind::Zip => list_zip(path),
        ArchKind::SevenZ => list_7z(path),
        ArchKind::Rar => list_rar(path),
        ArchKind::Tar | ArchKind::TarGz => list_tar(path, kind),
        ArchKind::Gz => list_gz(path),
    }
}

fn list_zip(path: &Path) -> Result<Listing, String> {
    let file = File::open(path).map_err(|e| format!("Cannot open {}: {}", path.display(), e))?;
    let mut ar = ZipArchive::new(file).map_err(|e| format!("Invalid ZIP archive: {}", e))?;
    let mut out = Vec::new();
    for i in 0..ar.len() {
        let f = ar
            .by_index_raw(i)
            .map_err(|e| format!("Cannot read ZIP index: {}", e))?;
        let name = f.name().replace('\\', "/");
        let is_dir = f.is_dir() || name.ends_with('/');
        let size = f.size();
        let packed = f.compressed_size();
        let modified = f.last_modified().map(|d| util::dos_datetime_string(&d)).unwrap_or_default();
        let crc = if is_dir { String::new() } else { format!("{:08X}", f.crc32()) };
        let method = if is_dir {
            "Store".to_string()
        } else if f.encrypted() {
            "Encrypted".to_string()
        } else {
            method_name(f.compression())
        };
        out.push(Entry {
            path: name.clone(),
            name,
            is_dir,
            size,
            packed,
            modified,
            crc,
            method,
        });
    }
    let comment = String::from_utf8_lossy(ar.comment()).to_string();
    Ok(Listing { entries: out, comment })
}

fn list_7z(path: &Path) -> Result<Listing, String> {
    let reader = sevenz_rust::SevenZReader::open(path, sevenz_rust::Password::empty())
        .map_err(|e| format!("Cannot open 7Z archive: {}", e))?;
    let mut out = Vec::new();
    for f in &reader.archive().files {
        let name = f.name().replace('\\', "/");
        let is_dir = f.is_directory();
        let modified = if f.has_last_modified_date {
            util::filetime_string(f.last_modified_date.to_raw())
        } else {
            String::new()
        };
        let crc = if f.has_crc { format!("{:08X}", f.crc as u32) } else { String::new() };
        out.push(Entry {
            path: name.clone(),
            name,
            is_dir,
            size: f.size,
            packed: f.compressed_size,
            modified,
            crc,
            method: if is_dir { "Store".into() } else { "LZMA2".into() },
        });
    }
    Ok(Listing { entries: out, comment: String::new() })
}

fn list_tar(path: &Path, kind: ArchKind) -> Result<Listing, String> {
    let f = File::open(path).map_err(|e| format!("Cannot open {}: {}", path.display(), e))?;
    let mut out = Vec::new();
    let mut walk = |mut ar: tar::Archive<Box<dyn Read>>| -> Result<(), String> {
        let entries = ar.entries().map_err(|e| e.to_string())?;
        for e in entries {
            let e = e.map_err(|e| format!("Invalid TAR archive: {}", e))?;
            let h = e.header();
            let name = String::from_utf8_lossy(&h.path_bytes()).replace('\\', "/");
            let is_dir = h.entry_type().is_dir();
            let size = h.size().unwrap_or(0);
            let modified = h
                .mtime()
                .ok()
                .and_then(|secs| std::time::UNIX_EPOCH.checked_add(std::time::Duration::from_secs(secs)))
                .map(util::system_time_string)
                .unwrap_or_default();
            out.push(Entry {
                path: name.clone(),
                name,
                is_dir,
                size,
                packed: size,
                modified,
                crc: String::new(),
                method: if is_dir { "Store".into() } else { kind.label().into() },
            });
        }
        Ok(())
    };
    if kind == ArchKind::TarGz {
        let dec = flate2::read::GzDecoder::new(f);
        walk(tar::Archive::new(Box::new(dec)))?;
    } else {
        walk(tar::Archive::new(Box::new(f)))?;
    }
    Ok(Listing { entries: out, comment: String::new() })
}

fn list_gz(path: &Path) -> Result<Listing, String> {
    let md = fs::metadata(path).map_err(|e| e.to_string())?;
    let name = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".into());
    Ok(Listing {
        entries: vec![Entry {
            path: name.clone(),
            name,
            is_dir: false,
            size: 0,
            packed: md.len(),
            modified: md.modified().map(util::system_time_string).unwrap_or_default(),
            crc: String::new(),
            method: "GZip".into(),
        }],
        comment: String::new(),
    })
}

// ---- RAR through UnRAR.exe --------------------------------------------

pub fn unrar_path() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    for var in ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"] {
        if let Ok(p) = std::env::var(var) {
            candidates.push(PathBuf::from(p).join("WinRAR").join("UnRAR.exe"));
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("UnRAR.exe"));
        }
    }
    for p in candidates {
        if p.is_file() {
            return Some(p);
        }
    }
    WhichUnrar::find()
}

struct WhichUnrar;
impl WhichUnrar {
    fn find() -> Option<PathBuf> {
        let paths = std::env::var_os("PATH")?;
        for dir in std::env::split_paths(&paths) {
            let p = dir.join("UnRAR.exe");
            if p.is_file() {
                return Some(p);
            }
        }
        None
    }
}

fn run_tool(exe: &Path, args: &[String]) -> Result<std::process::Output, String> {
    use std::os::windows::process::CommandExt;
    Command::new(exe)
        .args(args)
        .creation_flags(0x0800_0000)
        .output()
        .map_err(|e| format!("Cannot run {}: {}", exe.display(), e))
}

fn list_rar(path: &Path) -> Result<Listing, String> {
    let exe = unrar_path().ok_or_else(|| {
        "RAR support needs UnRAR.exe (installed with WinRAR) or UnRAR.dll.\n\
         Install WinRAR, or place UnRAR.exe next to WinrarX.exe."
            .to_string()
    })?;
    let args = vec![
        "lt".to_string(),
        "-c-".to_string(),
        "-scuc".to_string(),
        "-p-".to_string(),
        path.to_string_lossy().to_string(),
    ];
    let out = run_tool(&exe, &args)?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).to_string();
        return Err(format!("UnRAR failed: {}", if err.trim().is_empty() { text } else { err }.trim()));
    }
    let mut entries: Vec<Entry> = Vec::new();
    let mut cur: Option<Entry> = None;
    for line in text.lines() {
        if !line.starts_with(' ') {
            continue;
        }
        let trimmed = line.trim_start();
        let Some((key, value)) = trimmed.split_once(':') else { continue };
        let key = key.trim();
        let value = value.trim();
        match key {
            "Name" => {
                if let Some(e) = cur.take() {
                    entries.push(e);
                }
                cur = Some(Entry {
                    name: value.replace('\\', "/"),
                    path: value.replace('\\', "/"),
                    ..Default::default()
                });
            }
            "Type" => {
                if let Some(e) = cur.as_mut() {
                    e.is_dir = value.eq_ignore_ascii_case("Directory");
                }
            }
            "Size" => {
                if let Some(e) = cur.as_mut() {
                    e.size = value.parse().unwrap_or(0);
                }
            }
            "Packed size" => {
                if let Some(e) = cur.as_mut() {
                    e.packed = value.parse().unwrap_or(0);
                }
            }
            "Modified" => {
                if let Some(e) = cur.as_mut() {
                    e.modified = value.split(',').next().unwrap_or(value).to_string();
                }
            }
            "CRC32" => {
                if let Some(e) = cur.as_mut() {
                    e.crc = value.to_string();
                }
            }
            "Compression" => {
                if let Some(e) = cur.as_mut() {
                    e.method = "RAR".to_string();
                }
            }
            _ => {}
        }
    }
    if let Some(e) = cur {
        entries.push(e);
    }
    if entries.is_empty() {
        return Err("The file is not a valid RAR archive.".to_string());
    }
    Ok(Listing { entries, comment: String::new() })
}

// ---- extraction --------------------------------------------------------

struct Selection<'a> {
    all: bool,
    names: &'a [String],
}

impl<'a> Selection<'a> {
    fn new(names: &'a [String]) -> Self {
        Selection { all: names.is_empty(), names }
    }
    fn matches(&self, name: &str) -> bool {
        if self.all {
            return true;
        }
        let name = name.replace('\\', "/");
        self.names.iter().any(|n| {
            let n = n.replace('\\', "/");
            name == n || name.starts_with(&(n.clone() + "/"))
        })
    }
}

fn sanitized(dest: &Path, name: &str) -> Result<PathBuf, String> {
    util::safe_join(dest, name).ok_or_else(|| format!("Unsafe path in archive: {}", name))
}

pub fn extract(
    kind: ArchKind,
    path: &Path,
    names: &[String],
    dest: &Path,
    password: Option<&str>,
    progress: &Progress,
) -> Result<(), String> {
    match kind {
        ArchKind::Zip => extract_zip(path, names, dest, password, progress),
        ArchKind::SevenZ => extract_7z(path, names, dest, password, progress),
        ArchKind::Tar | ArchKind::TarGz => extract_tar(path, kind, names, dest, progress),
        ArchKind::Gz => extract_gz(path, dest, progress),
        ArchKind::Rar => extract_rar(path, names, dest, password, progress),
    }
}

fn extract_zip(
    path: &Path,
    names: &[String],
    dest: &Path,
    password: Option<&str>,
    progress: &Progress,
) -> Result<(), String> {
    let sel = Selection::new(names);
    let file = File::open(path).map_err(|e| format!("Cannot open archive: {}", e))?;
    let mut ar = ZipArchive::new(file).map_err(|e| format!("Invalid ZIP archive: {}", e))?;
    let mut total = 0u64;
    for i in 0..ar.len() {
        if let Ok(f) = ar.by_index_raw(i) {
            if sel.matches(f.name()) && !f.is_dir() {
                total += f.size();
            }
        }
    }
    progress.set_total(total.max(1));
    for i in 0..ar.len() {
        let (name, is_dir) = {
            let f = ar.by_index_raw(i).map_err(|e| format!("Cannot read archive: {}", e))?;
            (f.name().replace('\\', "/"), f.is_dir())
        };
        if !sel.matches(&name) {
            continue;
        }
        if is_dir {
            let out = sanitized(dest, &name)?;
            fs::create_dir_all(&out).map_err(|e| format!("Cannot create {}: {}", out.display(), e))?;
            continue;
        }
        let mut zf = match password {
            Some(p) => ar.by_index_decrypt(i, p.as_bytes()).map_err(|e| {
                zip_password_error(&e).unwrap_or_else(|| format!("Cannot open {}: {}", name, e))
            })?,
            None => ar.by_index(i).map_err(|e| {
                zip_password_error(&e).unwrap_or_else(|| format!("Cannot open {}: {}", name, e))
            })?,
        };
        let out_path = sanitized(dest, &name)?;
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Cannot create folder: {}", e))?;
        }
        let mut out = File::create(&out_path)
            .map_err(|e| format!("Cannot create {}: {}", out_path.display(), e))?;
        progress.set_text(&name);
        let mut buf = vec![0u8; 128 * 1024];
        loop {
            if progress.cancelled() {
                return Err(CANCELLED.to_string());
            }
            let n = zf.read(&mut buf).map_err(|e| zip_read_error(&name, e))?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n]).map_err(|e| format!("Write error: {}", e))?;
            progress.add(n as u64);
        }
    }
    Ok(())
}

fn sevenz_password(password: Option<&str>) -> sevenz_rust::Password {
    password.map(sevenz_rust::Password::from).unwrap_or_else(sevenz_rust::Password::empty)
}

fn extract_7z(
    path: &Path,
    names: &[String],
    dest: &Path,
    password: Option<&str>,
    progress: &Progress,
) -> Result<(), String> {
    let sel = Selection::new(names);
    let mut reader = sevenz_rust::SevenZReader::open(path, sevenz_password(password))
        .map_err(|e| format!("Cannot open 7Z archive: {}", e))?;
    let total: u64 = reader
        .archive()
        .files
        .iter()
        .filter(|f| !f.is_directory() && sel.matches(f.name()))
        .map(|f| f.size)
        .sum();
    progress.set_total(total.max(1));
    let mut io_error: Option<String> = None;
    let res = reader.for_each_entries(|entry, rd| {
        if progress.cancelled() {
            return Ok(false);
        }
        let name = entry.name().replace('\\', "/");
        if !sel.matches(&name) {
            return Ok(true);
        }
        if entry.is_directory() {
            if let Some(p) = util::safe_join(dest, &name) {
                let _ = fs::create_dir_all(&p);
            }
            return Ok(true);
        }
        let out_path = match util::safe_join(dest, &name) {
            Some(p) => p,
            None => {
                io_error = Some(format!("Unsafe path in archive: {}", name));
                return Ok(false);
            }
        };
        if let Some(parent) = out_path.parent() {
            if let Err(e) = fs::create_dir_all(parent) {
                io_error = Some(format!("Cannot create folder: {}", e));
                return Ok(false);
            }
        }
        progress.set_text(&name);
        let mut out = match File::create(&out_path) {
            Ok(f) => f,
            Err(e) => {
                io_error = Some(format!("Cannot create {}: {}", out_path.display(), e));
                return Ok(false);
            }
        };
        let mut buf = vec![0u8; 128 * 1024];
        loop {
            if progress.cancelled() {
                return Ok(false);
            }
            let n = match rd.read(&mut buf) {
                Ok(n) => n,
                Err(e) => {
                    io_error = Some(format!("{}: {}", name, e));
                    return Ok(false);
                }
            };
            if n == 0 {
                break;
            }
            if let Err(e) = out.write_all(&buf[..n]) {
                io_error = Some(format!("Write error: {}", e));
                return Ok(false);
            }
            progress.add(n as u64);
        }
        Ok(true)
    });
    if progress.cancelled() {
        return Err(CANCELLED.to_string());
    }
    if let Some(e) = io_error {
        return Err(e);
    }
    res.map_err(|e| format!("7Z extraction failed: {}", e))?;
    Ok(())
}

fn extract_tar(
    path: &Path,
    kind: ArchKind,
    names: &[String],
    dest: &Path,
    progress: &Progress,
) -> Result<(), String> {
    let sel = Selection::new(names);
    let f = File::open(path).map_err(|e| format!("Cannot open archive: {}", e))?;
    let reader: Box<dyn Read> = if kind == ArchKind::TarGz {
        Box::new(flate2::read::GzDecoder::new(f))
    } else {
        Box::new(f)
    };
    let mut ar = tar::Archive::new(reader);
    progress.set_total(0);
    let entries = ar.entries().map_err(|e| format!("Invalid TAR archive: {}", e))?;
    for e in entries {
        if progress.cancelled() {
            return Err(CANCELLED.to_string());
        }
        let mut e = e.map_err(|e| format!("Invalid TAR archive: {}", e))?;
        let h = e.header();
        let name = String::from_utf8_lossy(&h.path_bytes()).replace('\\', "/");
        if !sel.matches(&name) {
            continue;
        }
        let out_path = sanitized(dest, &name)?;
        if h.entry_type().is_dir() {
            fs::create_dir_all(&out_path).map_err(|e| format!("Cannot create folder: {}", e))?;
            continue;
        }
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Cannot create folder: {}", e))?;
        }
        progress.set_text(&name);
        let mut out = File::create(&out_path)
            .map_err(|e| format!("Cannot create {}: {}", out_path.display(), e))?;
        let mut buf = vec![0u8; 128 * 1024];
        loop {
            let n = e.read(&mut buf).map_err(|e| format!("{}: {}", name, e))?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n]).map_err(|e| format!("Write error: {}", e))?;
            progress.add(n as u64);
        }
    }
    Ok(())
}

fn extract_gz(path: &Path, dest: &Path, progress: &Progress) -> Result<(), String> {
    let name = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".into());
    let f = File::open(path).map_err(|e| format!("Cannot open archive: {}", e))?;
    let mut dec = flate2::read::GzDecoder::new(f);
    let out_path = dest.join(&name);
    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut out = File::create(&out_path).map_err(|e| format!("Cannot create output: {}", e))?;
    progress.set_total(0);
    progress.set_text(&name);
    let mut buf = vec![0u8; 128 * 1024];
    loop {
        if progress.cancelled() {
            return Err(CANCELLED.to_string());
        }
        let n = dec.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        progress.add(n as u64);
    }
    Ok(())
}

fn extract_rar(
    path: &Path,
    names: &[String],
    dest: &Path,
    password: Option<&str>,
    progress: &Progress,
) -> Result<(), String> {
    let exe = unrar_path().ok_or_else(|| {
        "RAR support needs UnRAR.exe (installed with WinRAR).".to_string()
    })?;
    let mut args: Vec<String> = vec![
        "x".into(),
        "-o+".into(),
        "-y".into(),
        "-c-".into(),
        "-scuc".into(),
    ];
    match password {
        Some(p) => args.push(format!("-p{}", p)),
        None => args.push("-p-".into()),
    }
    args.push(path.to_string_lossy().to_string());
    for n in names {
        args.push(n.clone());
    }
    let mut dest_str = dest.to_string_lossy().to_string();
    if !dest_str.ends_with('\\') {
        dest_str.push('\\');
    }
    args.push(dest_str);
    progress.set_text(&path.to_string_lossy());
    progress.set_total(0);
    let out = run_tool(&exe, &args)?;
    if !out.status.success() {
        let text = format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        if text.contains("password") {
            return Err(PASSWORD_REQUIRED.to_string());
        }
        let trimmed = text.trim();
        return Err(format!("UnRAR extraction failed:\n{}", trimmed));
    }
    if progress.cancelled() {
        return Err(CANCELLED.to_string());
    }
    Ok(())
}

// ---- testing -----------------------------------------------------------

#[derive(Default)]
pub struct TestReport {
    pub files: u64,
    pub bytes: u64,
    pub errors: Vec<String>,
}

pub fn test_archive(
    kind: ArchKind,
    path: &Path,
    password: Option<&str>,
    progress: &Progress,
) -> Result<TestReport, String> {
    match kind {
        ArchKind::Zip => test_zip(path, password, progress),
        ArchKind::SevenZ => test_7z(path, password, progress),
        ArchKind::Tar | ArchKind::TarGz => test_tar(path, kind, progress),
        ArchKind::Gz => test_gz(path, progress),
        ArchKind::Rar => test_rar(path, progress),
    }
}

fn test_zip(path: &Path, password: Option<&str>, progress: &Progress) -> Result<TestReport, String> {
    let file = File::open(path).map_err(|e| format!("Cannot open archive: {}", e))?;
    let mut ar = ZipArchive::new(file).map_err(|e| format!("Invalid ZIP archive: {}", e))?;
    let mut rep = TestReport::default();
    let mut total = 0u64;
    for i in 0..ar.len() {
        if let Ok(f) = ar.by_index_raw(i) {
            total += f.size();
        }
    }
    progress.set_total(total.max(1));
    for i in 0..ar.len() {
        let (name, is_dir) = {
            let f = ar.by_index_raw(i).map_err(|e| e.to_string())?;
            (f.name().to_string(), f.is_dir())
        };
        if is_dir {
            continue;
        }
        progress.set_text(&name);
        let mut zf = match password {
            Some(p) => match ar.by_index_decrypt(i, p.as_bytes()) {
                Ok(f) => f,
                Err(e) => {
                    if let Some(marker) = zip_password_error(&e) {
                        return Err(marker);
                    }
                    rep.errors.push(format!("{}: {}", name, e));
                    continue;
                }
            },
            None => match ar.by_index(i) {
                Ok(f) => f,
                Err(e) => {
                    if let Some(marker) = zip_password_error(&e) {
                        return Err(marker);
                    }
                    rep.errors.push(format!("{}: {}", name, e));
                    continue;
                }
            },
        };
        let mut buf = vec![0u8; 128 * 1024];
        loop {
            if progress.cancelled() {
                return Err(CANCELLED.to_string());
            }
            match zf.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    rep.bytes += n as u64;
                    progress.add(n as u64);
                }
                Err(e) => {
                    rep.errors.push(format!("{}: {}", name, e));
                    break;
                }
            }
        }
        rep.files += 1;
    }
    Ok(rep)
}

fn test_7z(path: &Path, password: Option<&str>, progress: &Progress) -> Result<TestReport, String> {
    let mut reader = sevenz_rust::SevenZReader::open(path, sevenz_password(password))
        .map_err(|e| format!("Cannot open 7Z archive: {}", e))?;
    let total: u64 = reader.archive().files.iter().filter(|f| !f.is_directory()).map(|f| f.size).sum();
    progress.set_total(total.max(1));
    let mut rep = TestReport::default();
    let mut err: Option<String> = None;
    reader
        .for_each_entries(|entry, rd| {
            if progress.cancelled() {
                return Ok(false);
            }
            if entry.is_directory() {
                return Ok(true);
            }
            progress.set_text(entry.name());
            let mut buf = vec![0u8; 128 * 1024];
            loop {
                match rd.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        rep.bytes += n as u64;
                        progress.add(n as u64);
                    }
                    Err(e) => {
                        err = Some(format!("{}: {}", entry.name(), e));
                        return Ok(false);
                    }
                }
            }
            rep.files += 1;
            Ok(true)
        })
        .map_err(|e| format!("7Z test failed: {}", e))?;
    if progress.cancelled() {
        return Err(CANCELLED.to_string());
    }
    if let Some(e) = err {
        rep.errors.push(e);
    }
    Ok(rep)
}

fn test_tar(path: &Path, kind: ArchKind, progress: &Progress) -> Result<TestReport, String> {
    let f = File::open(path).map_err(|e| format!("Cannot open archive: {}", e))?;
    let reader: Box<dyn Read> = if kind == ArchKind::TarGz {
        Box::new(flate2::read::GzDecoder::new(f))
    } else {
        Box::new(f)
    };
    let mut ar = tar::Archive::new(reader);
    let mut rep = TestReport::default();
    progress.set_total(0);
    let entries = ar.entries().map_err(|e| format!("Invalid TAR archive: {}", e))?;
    for e in entries {
        if progress.cancelled() {
            return Err(CANCELLED.to_string());
        }
        let mut e = e.map_err(|e| format!("Invalid TAR archive: {}", e))?;
        if e.header().entry_type().is_dir() {
            continue;
        }
        let name = String::from_utf8_lossy(&e.header().path_bytes()).to_string();
        progress.set_text(&name);
        let mut buf = vec![0u8; 128 * 1024];
        loop {
            let n = e.read(&mut buf).map_err(|e| format!("{}: {}", name, e))?;
            if n == 0 {
                break;
            }
            rep.bytes += n as u64;
            progress.add(n as u64);
        }
        rep.files += 1;
    }
    Ok(rep)
}

fn test_gz(path: &Path, progress: &Progress) -> Result<TestReport, String> {
    let f = File::open(path).map_err(|e| format!("Cannot open archive: {}", e))?;
    let mut dec = flate2::read::GzDecoder::new(f);
    let mut rep = TestReport::default();
    progress.set_total(0);
    let mut buf = vec![0u8; 128 * 1024];
    loop {
        if progress.cancelled() {
            return Err(CANCELLED.to_string());
        }
        let n = dec.read(&mut buf).map_err(|e| format!("GZip test failed: {}", e))?;
        if n == 0 {
            break;
        }
        rep.bytes += n as u64;
        progress.add(n as u64);
    }
    rep.files = 1;
    Ok(rep)
}

fn test_rar(path: &Path, progress: &Progress) -> Result<TestReport, String> {
    let exe = unrar_path().ok_or_else(|| "RAR support needs UnRAR.exe (installed with WinRAR).".to_string())?;
    let args = vec![
        "t".to_string(),
        "-scuc".to_string(),
        "-p-".to_string(),
        path.to_string_lossy().to_string(),
    ];
    progress.set_total(0);
    progress.set_text("Testing archive...");
    let out = run_tool(&exe, &args)?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let mut rep = TestReport::default();
    for line in text.lines() {
        if let Some(rest) = line.trim().strip_prefix("Testing     ") {
            let _ = rest;
            rep.files += 1;
        }
    }
    if !out.status.success() {
        rep.errors.push(text.trim().to_string());
    } else {
        // UnRAR prints "All OK" on success.
        rep.bytes = 0;
    }
    Ok(rep)
}

// ---- creation / modification -------------------------------------------

pub struct CreateOptions<'a> {
    pub archive: &'a Path,
    pub sources: &'a [PathBuf],
    pub level: i32,
    pub password: Option<&'a str>,
}

struct TreeItem {
    path: PathBuf,
    name: String,
    is_dir: bool,
    size: u64,
}

fn collect_tree(root: &Path, name: String, out: &mut Vec<TreeItem>) -> Result<(), String> {
    let md = fs::symlink_metadata(root).map_err(|e| format!("{}: {}", root.display(), e))?;
    if md.file_type().is_symlink() {
        return Ok(());
    }
    if md.is_dir() {
        out.push(TreeItem { path: root.to_path_buf(), name: name.clone(), is_dir: true, size: 0 });
        let mut children: Vec<PathBuf> = fs::read_dir(root)
            .map_err(|e| format!("{}: {}", root.display(), e))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .collect();
        children.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
        for child in children {
            let child_name = child
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            collect_tree(&child, format!("{}/{}", name, child_name), out)?;
        }
    } else if md.is_file() {
        out.push(TreeItem { path: root.to_path_buf(), name, is_dir: false, size: md.len() });
    }
    Ok(())
}

fn zip_options<'a>(
    level: i32,
    password: Option<&'a str>,
    mtime: Option<zip::DateTime>,
) -> zip::write::FileOptions<'a, ()> {
    let mut o = if level <= 0 {
        SimpleFileOptions::default().compression_method(CompressionMethod::Stored)
    } else {
        SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .compression_level(Some(level.clamp(1, 9) as i64))
    };
    if let Some(p) = password {
        if !p.is_empty() {
            o = o.with_aes_encryption(AesMode::Aes256, p);
        }
    }
    if let Some(dt) = mtime {
        o = o.last_modified_time(dt);
    }
    o
}

fn mtime_of(path: &Path) -> Option<zip::DateTime> {
    let md = fs::metadata(path).ok()?;
    let modified = md.modified().ok()?;
    let (y, mo, d, h, mi, s) = util::system_time_parts(modified)?;
    zip::DateTime::from_date_and_time(y, mo, d, h, mi, s).ok()
}

pub fn create_zip(opts: &CreateOptions, progress: &Progress) -> Result<u64, String> {
    if opts.sources.is_empty() {
        return Err("No files selected.".to_string());
    }
    let mut items = Vec::new();
    for src in opts.sources {
        let base = src
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "archive".into());
        collect_tree(src, base, &mut items)?;
    }
    let total: u64 = items.iter().filter(|i| !i.is_dir).map(|i| i.size).sum();
    progress.set_total(total.max(1));
    if let Some(parent) = opts.archive.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("Cannot create folder: {}", e))?;
        }
    }
    let file = File::create(opts.archive)
        .map_err(|e| format!("Cannot create {}: {}", opts.archive.display(), e))?;
    let mut zw = ZipWriter::new(file);
    for item in &items {
        if progress.cancelled() {
            return Err(CANCELLED.to_string());
        }
        let name = item.name.replace('\\', "/");
        progress.set_text(&name);
        let opts_file = zip_options(opts.level, opts.password, mtime_of(&item.path));
        if item.is_dir {
            let dir_name = format!("{}/", name.trim_end_matches('/'));
            zw.add_directory(dir_name, opts_file)
                .map_err(|e| format!("Cannot add folder {}: {}", name, e))?;
            continue;
        }
        zw.start_file(name.clone(), opts_file)
            .map_err(|e| format!("Cannot add {}: {}", name, e))?;
        let mut src = File::open(&item.path)
            .map_err(|e| format!("Cannot open {}: {}", item.path.display(), e))?;
        let mut buf = vec![0u8; 128 * 1024];
        loop {
            if progress.cancelled() {
                return Err(CANCELLED.to_string());
            }
            let n = src.read(&mut buf).map_err(|e| format!("Read error: {}", e))?;
            if n == 0 {
                break;
            }
            zw.write_all(&buf[..n]).map_err(|e| format!("Write error: {}", e))?;
            progress.add(n as u64);
        }
    }
    let file = zw.finish().map_err(|e| format!("Cannot finish archive: {}", e))?;
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    drop(file);
    Ok(len)
}

/// Rewrites a ZIP archive without the given entries. Selection semantics match
/// extraction (a folder name removes everything below it).
pub fn delete_zip_entries(
    path: &Path,
    names: &[String],
    password: Option<&str>,
    progress: &Progress,
) -> Result<(), String> {
    if names.is_empty() {
        return Err("Nothing selected.".to_string());
    }
    let sel = Selection::new(names);
    let file = File::open(path).map_err(|e| format!("Cannot open archive: {}", e))?;
    let mut ar = ZipArchive::new(file).map_err(|e| format!("Invalid ZIP archive: {}", e))?;
    let comment = ar.comment().to_vec();
    let tmp = path.with_extension(format!(
        "{}.winrarx.tmp",
        path.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_default()
    ));
    let mut total = 0u64;
    for i in 0..ar.len() {
        if let Ok(f) = ar.by_index_raw(i) {
            if !sel.matches(f.name()) {
                total += f.size();
            }
        }
    }
    progress.set_total(total.max(1));
    let out = File::create(&tmp).map_err(|e| format!("Cannot create temporary archive: {}", e))?;
    let mut zw = ZipWriter::new(out);
    if !comment.is_empty() {
        zw.set_comment(String::from_utf8_lossy(&comment).to_string());
    }
    for i in 0..ar.len() {
        let (name, is_dir, encrypted) = {
            let f = ar.by_index_raw(i).map_err(|e| e.to_string())?;
            (f.name().to_string(), f.is_dir(), f.encrypted())
        };
        if sel.matches(&name) {
            continue;
        }
        progress.set_text(&name);
        if is_dir {
            let o = SimpleFileOptions::default();
            let _ = zw.add_directory(name, o);
            continue;
        }
        if encrypted && password.is_none() {
            let _ = fs::remove_file(&tmp);
            return Err(PASSWORD_REQUIRED.to_string());
        }
        let mut zf = match password {
            Some(p) => ar.by_index_decrypt(i, p.as_bytes()).map_err(|e| {
                zip_password_error(&e).unwrap_or_else(|| e.to_string())
            })?,
            None => ar.by_index(i).map_err(|e| e.to_string())?,
        };
        let o = SimpleFileOptions::default().compression_method(zf.compression());
        zw.start_file(name, o).map_err(|e| e.to_string())?;
        let mut buf = vec![0u8; 128 * 1024];
        loop {
            if progress.cancelled() {
                drop(zw);
                let _ = fs::remove_file(&tmp);
                return Err(CANCELLED.to_string());
            }
            let n = zf.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            zw.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            progress.add(n as u64);
        }
    }
    let out = zw.finish().map_err(|e| e.to_string())?;
    drop(out);
    drop(ar);
    fs::remove_file(path).map_err(|e| format!("Cannot replace archive: {}", e))?;
    fs::rename(&tmp, path).map_err(|e| format!("Cannot replace archive: {}", e))?;
    Ok(())
}

/// Adds files to an existing ZIP archive, recompressing the old entries.
pub fn add_to_zip(
    path: &Path,
    sources: &[PathBuf],
    prefix: &str,
    level: i32,
    password: Option<&str>,
    progress: &Progress,
) -> Result<(), String> {
    let mut items = Vec::new();
    for src in sources {
        let base = src
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "file".into());
        let name = if prefix.is_empty() {
            base
        } else {
            format!("{}/{}", prefix.trim_matches('/'), base)
        };
        collect_tree(src, name, &mut items)?;
    }
    let file = File::open(path).map_err(|e| format!("Cannot open archive: {}", e))?;
    let mut ar = ZipArchive::new(file).map_err(|e| format!("Invalid ZIP archive: {}", e))?;
    let comment = ar.comment().to_vec();
    let tmp = path.with_extension("winrarx-add.tmp");
    let total: u64 = items.iter().filter(|i| !i.is_dir).map(|i| i.size).sum();
    progress.set_total(total.max(1));
    let out = File::create(&tmp).map_err(|e| format!("Cannot create temporary archive: {}", e))?;
    let mut zw = ZipWriter::new(out);
    if !comment.is_empty() {
        zw.set_comment(String::from_utf8_lossy(&comment).to_string());
    }
    let new_names: std::collections::HashSet<String> =
        items.iter().map(|i| i.name.replace('\\', "/")).collect();
    for i in 0..ar.len() {
        let name = {
            let f = ar.by_index_raw(i).map_err(|e| e.to_string())?;
            f.name().to_string()
        };
        if new_names.contains(&name) {
            continue;
        }
        let f = ar.by_index(i).map_err(|e| e.to_string())?;
        if f.is_dir() {
            let _ = zw.add_directory(name, SimpleFileOptions::default());
            continue;
        }
        let o = SimpleFileOptions::default().compression_method(f.compression());
        let mut f = f;
        zw.start_file(name, o).map_err(|e| e.to_string())?;
        let mut buf = vec![0u8; 128 * 1024];
        loop {
            let n = f.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            zw.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        }
    }
    for item in &items {
        if progress.cancelled() {
            drop(zw);
            let _ = fs::remove_file(&tmp);
            return Err(CANCELLED.to_string());
        }
        let name = item.name.replace('\\', "/");
        progress.set_text(&name);
        let o = zip_options(level, password, mtime_of(&item.path));
        if item.is_dir {
            let _ = zw.add_directory(format!("{}/", name.trim_end_matches('/')), o);
            continue;
        }
        zw.start_file(name, o).map_err(|e| e.to_string())?;
        let mut src = File::open(&item.path).map_err(|e| e.to_string())?;
        let mut buf = vec![0u8; 128 * 1024];
        loop {
            if progress.cancelled() {
                drop(zw);
                let _ = fs::remove_file(&tmp);
                return Err(CANCELLED.to_string());
            }
            let n = src.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            zw.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            progress.add(n as u64);
        }
    }
    let out = zw.finish().map_err(|e| e.to_string())?;
    drop(out);
    drop(ar);
    fs::remove_file(path).map_err(|e| format!("Cannot replace archive: {}", e))?;
    fs::rename(&tmp, path).map_err(|e| format!("Cannot replace archive: {}", e))?;
    Ok(())
}

pub fn zip_comment(path: &Path) -> Result<String, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let ar = ZipArchive::new(file).map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(ar.comment()).to_string())
}

pub fn set_zip_comment(path: &Path, comment: &str) -> Result<(), String> {
    // Rewriting the whole archive is the only reliable way with the zip crate.
    let file = File::open(path).map_err(|e| e.to_string())?;
    let mut ar = ZipArchive::new(file).map_err(|e| format!("Invalid ZIP archive: {}", e))?;
    let tmp = path.with_extension("winrarx-comment.tmp");
    let out = File::create(&tmp).map_err(|e| e.to_string())?;
    let mut zw = ZipWriter::new(out);
    zw.set_comment(comment.to_string());
    for i in 0..ar.len() {
        let name = {
            let f = ar.by_index_raw(i).map_err(|e| e.to_string())?;
            f.name().to_string()
        };
        let mut f = ar.by_index(i).map_err(|e| e.to_string())?;
        if f.is_dir() {
            let _ = zw.add_directory(name, SimpleFileOptions::default());
            continue;
        }
        let o = SimpleFileOptions::default().compression_method(f.compression());
        zw.start_file(name, o).map_err(|e| e.to_string())?;
        std::io::copy(&mut f, &mut zw).map_err(|e| e.to_string())?;
    }
    let out = zw.finish().map_err(|e| e.to_string())?;
    drop(out);
    drop(ar);
    fs::rename(&tmp, path).map_err(|e| format!("Cannot save archive: {}", e))?;
    Ok(())
}

pub fn archive_file_size(path: &Path) -> u64 {
    fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

#[allow(dead_code)]
pub fn kind_by_extension(path: &Path) -> Option<ArchKind> {
    detect(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join("winrarx-tests")
            .join(format!("{}-{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_file(path: &Path, data: &[u8]) {
        if let Some(p) = path.parent() {
            fs::create_dir_all(p).unwrap();
        }
        let mut f = fs::File::create(path).unwrap();
        f.write_all(data).unwrap();
    }

    fn sample(dir: &Path) -> Vec<PathBuf> {
        let a = dir.join("alpha.txt");
        let b = dir.join("docs").join("beta.bin");
        write_file(&a, b"hello winrarx");
        write_file(&b, &[7u8; 4096]);
        vec![a, b]
    }

    fn read(path: &Path) -> Vec<u8> {
        fs::read(path).unwrap()
    }

    #[test]
    fn zip_roundtrip() {
        let root = tmp("zip-rt");
        let src = root.join("src");
        let files = sample(&src);
        let archive = root.join("out.zip");
        let prog = Progress::new(0);

        create_zip(
            &CreateOptions {
                archive: &archive,
                sources: &files,
                level: 6,
                password: None,
            },
            &prog,
        )
        .unwrap();

        let listing = list(ArchKind::Zip, &archive).unwrap();
        let names: Vec<String> = listing.entries.iter().map(|e| e.name.clone()).collect();
        assert!(names.iter().any(|n| n.ends_with("alpha.txt")));
        assert!(names.iter().any(|n| n.ends_with("beta.bin")));

        let dest = root.join("dest");
        extract(ArchKind::Zip, &archive, &[], &dest, None, &prog).unwrap();
        let mut found = Vec::new();
        for e in walk(&dest) {
            if e.is_file() {
                found.push(e.file_name().unwrap().to_string_lossy().to_string());
            }
        }
        found.sort();
        assert_eq!(found, vec!["alpha.txt".to_string(), "beta.bin".to_string()]);
        let alpha = walk(&dest)
            .into_iter()
            .find(|p| p.ends_with("alpha.txt"))
            .unwrap();
        assert_eq!(read(&alpha), b"hello winrarx");

        // Partial extraction by entry name.
        let dest2 = root.join("dest2");
        extract(
            ArchKind::Zip,
            &archive,
            &["alpha.txt".to_string()],
            &dest2,
            None,
            &prog,
        )
        .unwrap();
        let files2 = walk(&dest2);
        assert!(files2.iter().any(|p| p.ends_with("alpha.txt")));
        assert!(!files2.iter().any(|p| p.ends_with("beta.bin")));
    }

    fn walk(dir: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        if let Ok(rd) = fs::read_dir(dir) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    out.push(p.clone());
                    out.extend(walk(&p));
                } else {
                    out.push(p);
                }
            }
        }
        out
    }

    #[test]
    fn zip_encrypted() {
        let root = tmp("zip-aes");
        let files = sample(&root.join("src"));
        let archive = root.join("secret.zip");
        let prog = Progress::new(0);
        create_zip(
            &CreateOptions {
                archive: &archive,
                sources: &files,
                level: 4,
                password: Some("hunter2"),
            },
            &prog,
        )
        .unwrap();

        let listing = list(ArchKind::Zip, &archive).unwrap();
        assert!(listing.entries.iter().any(|e| e.method.contains("Encrypted")));

        let dest = root.join("dest");
        let err = extract(ArchKind::Zip, &archive, &[], &dest, None, &prog).unwrap_err();
        assert_eq!(err, PASSWORD_REQUIRED);

        let err = extract(ArchKind::Zip, &archive, &[], &dest, Some("wrong"), &prog).unwrap_err();
        assert_eq!(err, WRONG_PASSWORD);

        extract(ArchKind::Zip, &archive, &[], &dest, Some("hunter2"), &prog).unwrap();
        assert!(walk(&dest).iter().any(|p| p.ends_with("alpha.txt")));
    }

    #[test]
    fn zip_modify_and_comment() {
        let root = tmp("zip-mod");
        let files = sample(&root.join("src"));
        let archive = root.join("mod.zip");
        let prog = Progress::new(0);
        create_zip(
            &CreateOptions {
                archive: &archive,
                sources: &files,
                level: 5,
                password: None,
            },
            &prog,
        )
        .unwrap();

        let extra = root.join("extra.txt");
        write_file(&extra, b"added later");
        add_to_zip(&archive, &[extra], "more", 5, None, &prog).unwrap();
        let listing = list(ArchKind::Zip, &archive).unwrap();
        assert!(listing.entries.iter().any(|e| e.name == "more/extra.txt"));

        set_zip_comment(&archive, "a comment").unwrap();
        assert_eq!(zip_comment(&archive).unwrap(), "a comment");
        assert_eq!(list(ArchKind::Zip, &archive).unwrap().comment, "a comment");

        let target = listing
            .entries
            .iter()
            .find(|e| e.name == "more/extra.txt")
            .unwrap()
            .name
            .clone();
        delete_zip_entries(&archive, &[target], None, &prog).unwrap();
        let listing = list(ArchKind::Zip, &archive).unwrap();
        assert!(!listing.entries.iter().any(|e| e.name == "more/extra.txt"));
        assert_eq!(listing.comment, "a comment");
    }

    #[test]
    fn tar_and_targz() {
        let root = tmp("tar-rt");
        let src = root.join("src");
        let files = sample(&src);

        for (kind, name) in [(ArchKind::Tar, "out.tar"), (ArchKind::TarGz, "out.tar.gz")] {
            let archive = root.join(name);
            let file = fs::File::create(&archive).unwrap();
            if kind == ArchKind::TarGz {
                let enc = flate2::write::GzEncoder::new(file, flate2::Compression::default());
                let mut builder = tar::Builder::new(enc);
                for f in &files {
                    builder
                        .append_path_with_name(f, f.file_name().unwrap())
                        .unwrap();
                }
                let enc = builder.into_inner().unwrap();
                enc.finish().unwrap();
            } else {
                let mut builder = tar::Builder::new(file);
                for f in &files {
                    builder
                        .append_path_with_name(f, f.file_name().unwrap())
                        .unwrap();
                }
                builder.finish().unwrap();
            }

            let prog = Progress::new(0);
            let listing = list(kind, &archive).unwrap();
            assert_eq!(listing.entries.len(), 2, "{}", name);

            let dest = root.join(format!("dest-{}", name.replace('.', "_")));
            extract(kind, &archive, &[], &dest, None, &prog).unwrap();
            let out = walk(&dest);
            assert!(out.iter().any(|p| p.ends_with("alpha.txt")), "{}", name);
        }
    }

    #[test]
    fn sevenz_roundtrip() {
        let root = tmp("7z-rt");
        let archive = root.join("out.7z");
        let payload = b"seven zip payload".to_vec();

        let payload_file = root.join("payload-src.txt");
        write_file(&payload_file, &payload);
        let mut writer = sevenz_rust::SevenZWriter::create(&archive).unwrap();
        let entry = sevenz_rust::SevenZArchiveEntry::from_path(&payload_file, "payload.txt".to_string());
        writer
            .push_archive_entry(entry, Some(std::io::Cursor::new(payload.clone())))
            .unwrap();
        writer.finish().unwrap();

        let prog = Progress::new(0);
        let listing = list(ArchKind::SevenZ, &archive).unwrap();
        assert!(listing.entries.iter().any(|e| e.name == "payload.txt"));

        let dest = root.join("dest");
        extract(ArchKind::SevenZ, &archive, &[], &dest, None, &prog).unwrap();
        assert_eq!(read(&dest.join("payload.txt")), payload);
    }
}
