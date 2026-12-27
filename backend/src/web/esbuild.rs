// Ejecutable de esbuild: usa el de la variable ESBUILD o el de frontend/.esbuild/<versión>/; si falta, lo descarga y verifica su SHA-512.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use base64::Engine;

pub const VERSION: &str = "0.28.2";

/// (sistema, arquitectura, paquete, archivo dentro del paquete, SHA-512 en base64 que publica el registro).
const PAQUETES: &[(&str, &str, &str, &str, &str)] = &[
    ("linux", "x86_64", "linux-x64", "package/bin/esbuild", "4xTZr1FUmSoQW4XIWmit3tzQrUTZM+N3P0XV8xROKYF50XfI7xeO90+1bZvNwxIufQ9hDQVRJH5YhgPVF8A/HQ=="),
    ("windows", "x86_64", "win32-x64", "package/esbuild.exe", "5ebpxr3nWMzrL/rnUI755Jkuee0bHL/Gq0WTF9lvcpv73wAp5eu8MfBUgWK9bhWvZjj7yX8etf/8tI8Ney695g=="),
];

pub async fn obtener(trabajo: &Path) -> Result<PathBuf> {
    if let Some(propio) = std::env::var_os("ESBUILD").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(propio));
    }
    let (so, arq) = (std::env::consts::OS, std::env::consts::ARCH);
    let Some((_, _, paquete, interno, hash)) = PAQUETES.iter().find(|p| p.0 == so && p.1 == arq) else {
        bail!("no hay un esbuild configurado para {so}/{arq}: instale esbuild {VERSION} y ponga su ruta en la variable ESBUILD");
    };
    let destino = trabajo.join(VERSION).join(format!("esbuild{}", std::env::consts::EXE_SUFFIX));
    if destino.exists() {
        return Ok(destino);
    }
    let url = format!("https://registry.npmjs.org/@esbuild/{paquete}/-/{paquete}-{VERSION}.tgz");
    log::info!("Descargando esbuild {VERSION} (solo la primera vez)");
    let tgz = descargar(&url).await.with_context(|| format!("no se pudo descargar esbuild de {url}"))?;
    verificar(&tgz, hash)?;
    let binario = extraer(&tgz, interno)?;
    std::fs::create_dir_all(trabajo.join(VERSION))?;
    // Se escribe con otro nombre y se renombra: una corrida interrumpida no deja un ejecutable a medias.
    let parcial = destino.with_extension("parcial");
    std::fs::write(&parcial, binario)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&parcial, std::fs::Permissions::from_mode(0o755))?;
    }
    std::fs::rename(&parcial, &destino)?;
    Ok(destino)
}

async fn descargar(url: &str) -> Result<Vec<u8>> {
    let http = reqwest::Client::builder().timeout(Duration::from_secs(60)).build()?;
    let mut intento = 1;
    loop {
        let r = async { anyhow::Ok(http.get(url).send().await?.error_for_status()?.bytes().await?.to_vec()) }.await;
        match r {
            Err(e) if intento < 3 => {
                log::debug!("esbuild: intento {intento} falló: {e}");
                tokio::time::sleep(Duration::from_secs(2 * intento)).await;
                intento += 1;
            }
            otro => return otro,
        }
    }
}

fn verificar(datos: &[u8], esperado: &str) -> Result<()> {
    let real = base64::engine::general_purpose::STANDARD.encode(ring::digest::digest(&ring::digest::SHA512, datos));
    if real != esperado {
        bail!("el paquete de esbuild no coincide con su SHA-512 (esperado {esperado}, recibido {real})");
    }
    Ok(())
}

/// Contenido de un archivo de un .tgz (cabeceras tar de 512 bytes, contenido alineado a 512).
fn extraer(tgz: &[u8], nombre: &str) -> Result<Vec<u8>> {
    let mut tar = Vec::new();
    flate2::read::GzDecoder::new(tgz).read_to_end(&mut tar)?;
    let texto = |b: &[u8]| String::from_utf8_lossy(b).trim_matches(['\0', ' ']).to_string();
    let mut i = 0;
    while let Some(cab) = tar.get(i..i + 512).filter(|c| c[0] != 0) {
        let largo = usize::from_str_radix(&texto(&cab[124..136]), 8).context("cabecera tar inválida")?;
        let datos = tar.get(i + 512..i + 512 + largo).context("paquete tar incompleto")?;
        if texto(&cab[..100]) == nombre {
            return Ok(datos.to_vec());
        }
        i += 512 + largo.div_ceil(512) * 512;
    }
    bail!("el paquete de esbuild no contiene {nombre}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn tgz(archivos: &[(&str, &[u8])]) -> Vec<u8> {
        let mut tar = Vec::new();
        for (n, d) in archivos {
            let mut cab = [0u8; 512];
            cab[..n.len()].copy_from_slice(n.as_bytes());
            cab[124..135].copy_from_slice(format!("{:011o}", d.len()).as_bytes());
            tar.extend_from_slice(&cab);
            tar.extend_from_slice(d);
            tar.resize(tar.len().next_multiple_of(512), 0);
        }
        tar.resize(tar.len() + 1024, 0);
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(&tar).unwrap();
        gz.finish().unwrap()
    }

    #[test]
    fn extrae_el_archivo_pedido() {
        let datos = vec![7u8; 700];
        let t = tgz(&[("package/package.json", b"{}"), ("package/bin/esbuild", &datos)]);
        assert_eq!(extraer(&t, "package/bin/esbuild").unwrap(), datos);
        assert!(extraer(&t, "package/otro").is_err());
    }

    #[test]
    fn rechaza_un_paquete_alterado() {
        let sha_vacio = "z4PhNX7vuL3xVChQ1m2AB9Yg5AULVxXcg/SpIdNs6c5H0NE8XYXysP+DGNKHfuwvY7kxvUdBeoGlODJ6+SfaPg==";
        assert!(verificar(b"", sha_vacio).is_ok());
        assert!(verificar(b"x", sha_vacio).is_err());
    }
}
