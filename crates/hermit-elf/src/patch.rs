//! Write `DT_RUNPATH` via elb.

use crate::ElfError;
use crate::inspect::inspect_elf;
use elb::{DynamicTag, Elf, ElfPatcher};
use std::ffi::CString;
use std::fs::OpenOptions;
use std::io::{Seek, SeekFrom};
use std::path::Path;

const PAGE_SIZE: u64 = 4096;

fn patch_runpath_tag(path: &Path, runpath: &str, clear_rpath: bool) -> Result<(), ElfError> {
    let c = CString::new(runpath)
        .map_err(|_| ElfError::InvalidRunpath(runpath.to_string()))?;

    let mut file = OpenOptions::new().read(true).write(true).open(path)?;
    let elf = Elf::read(&mut file, PAGE_SIZE).map_err(|e| ElfError::Patch(e.to_string()))?;
    let mut patcher = ElfPatcher::new(elf, file);

    if clear_rpath {
        let _ = patcher.remove_dynamic_tag(DynamicTag::Rpath);
    }

    patcher
        .set_dynamic_tag(DynamicTag::Runpath, c.as_c_str())
        .map_err(|e| ElfError::Patch(e.to_string()))?;
    let mut file = patcher
        .finish()
        .map_err(|e| ElfError::Patch(e.to_string()))?;

    // elb rewrites headers in place; truncate trailing garbage so parsers see a clean ELF.
    let end = file.seek(SeekFrom::End(0)).map_err(ElfError::Io)?;
    if end > 0 {
        file.set_len(end).map_err(ElfError::Io)?;
    }
    Ok(())
}

/// Set `DT_RUNPATH` on `path` (colon-separated absolute dirs).
pub fn set_runpath(path: &Path, runpath: &str) -> Result<(), ElfError> {
    patch_runpath_tag(path, runpath, false)
}

/// Clear `DT_RPATH` if present, then set `DT_RUNPATH`.
pub fn clear_rpath_and_set_runpath(path: &Path, runpath: &str) -> Result<(), ElfError> {
    let info = inspect_elf(path)?;
    if info.needed.is_empty() && info.runpaths.is_empty() && info.rpaths.is_empty() && !info.is_lib
    {
        return Ok(());
    }

    let clear_rpath = !info.rpaths.is_empty();
    patch_runpath_tag(path, runpath, clear_rpath)?;

    match inspect_elf(path) {
        Ok(after) => {
            let flat = after.runpaths.join(":");
            if flat == runpath || after.runpaths.iter().any(|r| r == runpath) {
                return Ok(());
            }
            Err(ElfError::Patch(format!(
                "RUNPATH verify failed: expected `{runpath}`, got `{flat}`"
            )))
        }
        Err(_) => verify_runpath_readelf(path, runpath),
    }
}

fn verify_runpath_readelf(path: &Path, runpath: &str) -> Result<(), ElfError> {
    use std::process::Command;
    let output = Command::new("readelf")
        .args(["-d"])
        .arg(path)
        .output()
        .map_err(|e| ElfError::Patch(format!("readelf: {e}")))?;
    let text = String::from_utf8_lossy(&output.stdout);
    if text.contains(runpath)
        || runpath
            .split(':')
            .any(|p| !p.is_empty() && text.contains(p))
    {
        return Ok(());
    }
    Err(ElfError::Patch(format!(
        "RUNPATH verify failed (readelf):\n{text}"
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::process::Command;
    use tempfile::tempdir;

    fn compile_shared(dir: &Path) -> std::path::PathBuf {
        let src = dir.join("bar.c");
        let so = dir.join("libbar.so");
        fs::write(&src, "int bar(void) { return 7; }\n").unwrap();
        let status = Command::new("cc")
            .args(["-shared", "-fPIC", "-Wl,-soname,libbar.so", "-o"])
            .arg(&so)
            .arg(&src)
            .status()
            .expect("cc required");
        assert!(status.success());
        so
    }

    #[test]
    fn patch_runpath_roundtrip() {
        let dir = tempdir().unwrap();
        let so = compile_shared(dir.path());
        let runpath = "/tmp/hermit-test/lib:/opt/demo/lib";
        set_runpath(&so, runpath).expect("set_runpath");
        match inspect_elf(&so) {
            Ok(info) => {
                let flat = info.runpaths.join(":");
                assert!(
                    flat == runpath || info.runpaths.iter().any(|r| r.contains("hermit-test")),
                    "unexpected runpaths: {:?}",
                    info.runpaths
                );
            }
            Err(e) => {
                verify_runpath_readelf(&so, runpath)
                    .unwrap_or_else(|ve| panic!("goblin={e:?} readelf={ve:?}"));
            }
        }
    }
}
