//! Read dynamic ELF tags (`DT_NEEDED`, `DT_RUNPATH`, ...).

use crate::ElfError;
use goblin::elf::Elf;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElfInfo {
    pub needed: Vec<String>,
    pub runpaths: Vec<String>,
    pub rpaths: Vec<String>,
    pub soname: Option<String>,
    pub is_lib: bool,
    pub is_64: bool,
}

pub fn inspect_elf(path: &Path) -> Result<ElfInfo, ElfError> {
    let bytes = fs::read(path)?;
    let elf = Elf::parse(&bytes).map_err(|e| ElfError::Parse(e.to_string()))?;

    Ok(ElfInfo {
        needed: elf.libraries.iter().map(|s| (*s).to_string()).collect(),
        runpaths: elf.runpaths.iter().map(|s| (*s).to_string()).collect(),
        rpaths: elf.rpaths.iter().map(|s| (*s).to_string()).collect(),
        soname: elf.soname.map(|s| s.to_string()),
        is_lib: elf.is_lib,
        is_64: elf.is_64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;
    use tempfile::tempdir;

    fn compile_shared(dir: &Path, name: &str, source: &str) -> std::path::PathBuf {
        let src = dir.join(format!("{name}.c"));
        let so = dir.join(format!("lib{name}.so"));
        fs::write(&src, source).unwrap();
        let status = Command::new("cc")
            .args([
                "-shared",
                "-fPIC",
                "-Wl,-soname",
                &format!("lib{name}.so"),
                "-o",
            ])
            .arg(&so)
            .arg(&src)
            .status()
            .expect("cc must be available for fixture tests");
        assert!(status.success(), "cc failed to build shared lib");
        so
    }

    #[test]
    fn inspect_shared_object_soname_and_needed() {
        let dir = tempdir().unwrap();
        let so = compile_shared(
            dir.path(),
            "foo",
            "int foo(void) { return 42; }\n",
        );
        let info = inspect_elf(&so).unwrap();
        assert!(info.is_lib);
        assert_eq!(info.soname.as_deref(), Some("libfoo.so"));
        // Typically links libc
        assert!(
            info.needed.iter().any(|n| n.contains("libc")),
            "expected libc in DT_NEEDED, got {:?}",
            info.needed
        );
    }
}
