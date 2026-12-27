// Sitio estático: compila frontend/src con esbuild, copia public/, arma index.html con la política de seguridad (CSP) y deja en dist/ una copia
// .html por página, para que abrir o recargar cualquier dirección responda 200 en GitHub Pages.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

mod esbuild;
mod pruebas;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{bail, Context, Result};
pub use pruebas::probar;
use base64::Engine;
use regex::Regex;
use serde_json::Value;

const ENTRADA: &str = "src/main.js";
const ETIQUETA_ENTRADA: &str = "<script type=\"module\" src=\"/src/main.js\"></script>";
const CHARSET: &str = "<meta charset=\"utf-8\">";
/// Carpeta de trabajo dentro de frontend/: el ejecutable de esbuild y la compilación antes de pasar a dist/.
const TRABAJO: &str = ".esbuild";

/// Subruta del sitio con barra inicial y final: «repo», «/repo» y «/repo/» dan «/repo/»; vacía, «/».
pub fn normalizar_base(base: &str) -> String {
    match base.trim_matches('/') {
        "" => "/".into(),
        b => format!("/{b}/"),
    }
}

/// Arma el sitio en `dir`/dist y devuelve cuántas páginas quedaron.
pub async fn armar(dir: &Path, base: &str) -> Result<usize> {
    let trabajo = dir.join(TRABAJO);
    let plantilla = leer(&dir.join("index.html"))?;
    let paginas = paginas(&leer(&dir.join("src/pages.js"))?)?;
    // La ruta debe ser absoluta: esbuild corre con frontend/ como carpeta actual.
    let binario = std::path::absolute(esbuild::obtener(&trabajo).await?)?;

    let salida = trabajo.join("assets");
    borrar(&salida)?;
    let estado = Command::new(&binario)
        .current_dir(dir)
        .args([&format!("main={ENTRADA}"), "--bundle", "--splitting", "--format=esm", "--minify", "--log-level=warning", "--loader:.woff2=file"])
        .args(["--target=chrome111,edge111,firefox114,safari16.4", "--entry-names=[name]-[hash]", "--chunk-names=[name]-[hash]", "--asset-names=[name]-[hash]"])
        .arg(format!("--outdir={TRABAJO}/assets"))
        .arg(format!("--metafile={TRABAJO}/meta.json"))
        .arg(format!("--public-path={base}assets/"))
        .arg(format!("--define:__BASE__={}", serde_json::to_string(base)?))
        .status()
        .with_context(|| format!("no se pudo ejecutar {}", binario.display()))?;
    if !estado.success() {
        bail!("esbuild no pudo compilar el sitio ({estado})");
    }
    let meta: Value = serde_json::from_str(&leer(&trabajo.join("meta.json"))?)?;
    let html = con_csp(&con_compilados(&plantilla, &meta, base)?)?;

    // dist/ se reemplaza solo cuando todo lo anterior salió bien.
    let dist = dir.join("dist");
    borrar(&dist)?;
    copiar(&dir.join("public"), &dist)?;
    copiar(&salida, &dist.join("assets"))?;
    for p in paginas.iter().map(String::as_str).chain(["404"]) {
        std::fs::write(dist.join(format!("{p}.html")), &html)?;
    }
    Ok(paginas.len() + 1)
}

/// Sirve dist/ con el servidor de esbuild hasta que se interrumpe (Ctrl+C).
pub async fn servir(dir: &Path, puerto: u16) -> Result<()> {
    let binario = std::path::absolute(esbuild::obtener(&dir.join(TRABAJO)).await?)?;
    let mut hijo = Command::new(binario)
        .current_dir(dir)
        .args([&format!("--serve=localhost:{puerto}"), "--servedir=dist", "--serve-fallback=dist/404.html"])
        .stdin(Stdio::piped())
        .spawn()?;
    // esbuild termina al cerrarse su entrada estándar, y wait() la cierra: se retira antes para mantenerla abierta.
    let _entrada = hijo.stdin.take();
    let estado = hijo.wait()?;
    if !estado.success() {
        bail!("el servidor local terminó ({estado}); si el puerto {puerto} está ocupado, elija otro con --puerto");
    }
    Ok(())
}

fn leer(ruta: &Path) -> Result<String> {
    std::fs::read_to_string(ruta).with_context(|| format!("no se pudo leer {}", ruta.display()))
}

/// Nombres de las páginas, de la lista PAGES de src/pages.js.
fn paginas(js: &str) -> Result<Vec<String>> {
    let lista = js.split_once("PAGES = [").and_then(|(_, r)| r.split_once(']')).context("src/pages.js no define PAGES")?.0;
    let nombres: Vec<String> = Regex::new(r"'([a-z0-9-]+)'")?.captures_iter(lista).map(|c| c[1].to_string()).collect();
    if !nombres.iter().any(|n| n == "index") {
        bail!("PAGES no incluye la página index");
    }
    Ok(nombres)
}

/// Reemplaza el script de entrada por los archivos compilados; los módulos que la entrada importa se precargan.
fn con_compilados(plantilla: &str, meta: &Value, base: &str) -> Result<String> {
    if !plantilla.contains(ETIQUETA_ENTRADA) {
        bail!("index.html no tiene el script de entrada esperado: {ETIQUETA_ENTRADA}");
    }
    let url = |ruta: &str| format!("{base}assets/{}", ruta.rsplit('/').next().unwrap_or(ruta));
    let salidas = meta["outputs"].as_object().context("el metafile de esbuild no tiene salidas")?;
    let (js, info) = salidas.iter().find(|(_, o)| o["entryPoint"] == ENTRADA).context("el metafile de esbuild no tiene la entrada")?;
    let css = info["cssBundle"].as_str().context("la entrada no generó CSS")?;
    let mut cabeza = format!("  <script type=\"module\" src=\"{}\"></script>\n", url(js));
    for i in info["imports"].as_array().into_iter().flatten().filter(|i| i["kind"] == "import-statement") {
        cabeza += &format!("  <link rel=\"modulepreload\" href=\"{}\">\n", url(i["path"].as_str().unwrap_or_default()));
    }
    cabeza += &format!("  <link rel=\"stylesheet\" href=\"{}\">\n</head>", url(css));
    Ok(plantilla.replacen(ETIQUETA_ENTRADA, "", 1).replacen("</head>", &cabeza, 1))
}

/// Hash CSP (sha256) del contenido exacto de cada <script> sin src.
fn hashes_de_scripts(html: &str) -> Result<Vec<String>> {
    let re = Regex::new(r"(?is)<script([^>]*)>(.*?)</script>")?;
    let hash = |t: &str| base64::engine::general_purpose::STANDARD.encode(ring::digest::digest(&ring::digest::SHA256, t.as_bytes()));
    Ok(re.captures_iter(html).filter(|c| !c[1].to_lowercase().contains(" src=")).map(|c| format!("'sha256-{}'", hash(&c[2]))).collect())
}

/// GitHub Pages no permite cabeceras propias: la política va en un <meta> (donde frame-ancestors no funciona).
fn politica_csp(html: &str) -> Result<String> {
    let scripts = format!("script-src 'self' {}", hashes_de_scripts(html)?.join(" "));
    Ok([
        "default-src 'self'",
        scripts.trim(),
        "style-src 'self' 'unsafe-inline'", // Lit, los SVG y Plotly escriben estilos en línea
        "img-src 'self' data: blob:",       // el icono es un data: y Plotly exporta imágenes con blob:
        "font-src 'self' data:",
        "connect-src 'self'",
        "object-src 'none'",
        "base-uri 'self'",
        "form-action 'self'",
    ]
    .join("; "))
}

fn con_csp(html: &str) -> Result<String> {
    // El navegador calcula los hashes con saltos LF aunque el archivo tenga CRLF.
    let html = html.replace("\r\n", "\n");
    if !html.contains(CHARSET) {
        bail!("index.html no tiene {CHARSET}: sin esa línea el sitio quedaría sin CSP");
    }
    let meta = format!("{CHARSET}\n  <meta http-equiv=\"Content-Security-Policy\" content=\"{}\">", politica_csp(&html)?);
    Ok(html.replacen(CHARSET, &meta, 1))
}

fn borrar(dir: &Path) -> Result<()> {
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e).with_context(|| format!("no se pudo borrar {}", dir.display())),
        _ => Ok(()),
    }
}

fn copiar(de: &Path, a: &Path) -> Result<()> {
    std::fs::create_dir_all(a)?;
    for e in std::fs::read_dir(de).with_context(|| format!("no se pudo leer {}", de.display()))? {
        let e = e?;
        let destino: PathBuf = a.join(e.file_name());
        if e.file_type()?.is_dir() {
            copiar(&e.path(), &destino)?;
        } else {
            std::fs::copy(e.path(), destino)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const INDEX: &str = include_str!("../../../frontend/index.html");
    const PAGES: &str = include_str!("../../../frontend/src/pages.js");

    fn meta() -> Value {
        json!({ "outputs": {
            ".esbuild/assets/otro-B.js": { "imports": [] },
            ".esbuild/assets/main-A.js": {
                "entryPoint": "src/main.js", "cssBundle": ".esbuild/assets/main-C.css",
                "imports": [{ "path": ".esbuild/assets/chunk-D.js", "kind": "import-statement" }, { "path": ".esbuild/assets/Vista-E.js", "kind": "dynamic-import" }]
            }
        } })
    }

    #[test]
    fn base_con_una_barra_a_cada_lado() {
        for (de, a) in [("", "/"), ("/", "/"), ("repo", "/repo/"), ("/repo", "/repo/"), ("/repo/", "/repo/")] {
            assert_eq!(normalizar_base(de), a);
        }
    }

    #[test]
    fn el_index_queda_con_los_compilados_bajo_la_base() {
        let h = con_compilados(INDEX, &meta(), "/repo/").unwrap();
        assert!(!h.contains("/src/main.js"));
        assert!(h.contains(r#"<script type="module" src="/repo/assets/main-A.js"></script>"#));
        assert!(h.contains(r#"<link rel="stylesheet" href="/repo/assets/main-C.css">"#));
        assert!(h.contains(r#"<link rel="modulepreload" href="/repo/assets/chunk-D.js">"#));
        assert!(!h.contains("Vista-E.js"), "las vistas diferidas no se precargan");
        assert!(con_compilados("<html></html>", &meta(), "/").is_err());
    }

    #[test]
    fn hashea_solo_los_scripts_en_linea() {
        let h = hashes_de_scripts(r#"<script></script><script type="module" src="/x.js"></script>"#).unwrap();
        assert_eq!(h, ["'sha256-47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU='"]);
        assert_eq!(hashes_de_scripts(INDEX).unwrap().len(), 1, "el index solo tiene en línea el script del tema");
    }

    #[test]
    fn la_politica_no_permite_eval_ni_origenes_externos() {
        let p = politica_csp(INDEX).unwrap();
        for no in ["unsafe-eval", "http:", "https:", "*"] {
            assert!(!p.contains(no), "{no}");
        }
        assert!(p.contains("object-src 'none'") && p.contains("connect-src 'self'"));
        assert!(p.contains(&hashes_de_scripts(INDEX).unwrap()[0]));
    }

    #[test]
    fn la_csp_va_tras_el_charset_y_no_depende_de_los_saltos_de_linea() {
        let lf = con_csp(&INDEX.replace("\r\n", "\n")).unwrap();
        assert!(lf.contains("<meta charset=\"utf-8\">\n  <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'self'"));
        assert_eq!(lf.matches("Content-Security-Policy").count(), 1);
        assert_eq!(con_csp(&INDEX.replace("\r\n", "\n").replace('\n', "\r\n")).unwrap(), lf);
        assert!(con_csp("<html></html>").is_err());
    }

    #[test]
    fn lee_las_paginas_del_sitio() {
        let p = paginas(PAGES).unwrap();
        assert_eq!(p[0], "index");
        assert!(p.contains(&"panel-ficha".to_string()) && p.len() >= 17);
        assert!(paginas("export const X = [];").is_err());
    }

    #[test]
    fn copia_y_borra_carpetas() {
        let t = tempfile::tempdir().unwrap();
        let (a, b) = (t.path().join("a"), t.path().join("b"));
        std::fs::create_dir_all(a.join("x/y")).unwrap();
        std::fs::write(a.join("x/y/z.json"), "1").unwrap();
        copiar(&a, &b).unwrap();
        assert_eq!(std::fs::read_to_string(b.join("x/y/z.json")).unwrap(), "1");
        borrar(&b).unwrap();
        borrar(&b).unwrap();
        assert!(!b.exists());
    }
}
