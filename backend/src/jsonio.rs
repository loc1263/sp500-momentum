// Escritura de archivos JSON de salida: se reemplazan de una vez, así un error a medio camino no deja un archivo a medias.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::path::{Path, PathBuf};

use anyhow::Result;

fn tmp_of(path: &Path) -> PathBuf {
    let mut name = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(format!(".{}.nuevo", std::process::id()));
    path.with_file_name(name)
}

/// Escribe `text` en `path` (creando las carpetas) mediante un archivo temporal y un renombrado.
pub fn write_atomic(path: &Path, text: &str) -> Result<()> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = tmp_of(path);
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// Lee un JSON; `None` si el archivo no existe.
pub fn read_opt(path: &Path) -> Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_into_new_folders_and_replaces() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a/b/x.json");
        write_atomic(&p, "1").unwrap();
        write_atomic(&p, "2").unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "2");
        assert!(!tmp_of(&p).exists());
        assert_eq!(read_opt(&p).unwrap().as_deref(), Some("2"));
        assert!(read_opt(&dir.path().join("nada")).unwrap().is_none());
    }
}
