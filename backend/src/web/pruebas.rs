// Pruebas del frontend en Chrome sin ventana: compila src/**/*.test.js con esbuild, sirve el resultado en un puerto local, abre Chrome y
// espera que la página de pruebas envíe los resultados.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use serde::Deserialize;

const LIMITE: Duration = Duration::from_secs(180);
const PAGINA: &str = include_str!("pruebas.html");
const MARCO: &str = include_str!("marco.html");

#[derive(Deserialize)]
struct Archivo {
    archivo: String,
    pruebas: Vec<Prueba>,
}

#[derive(Deserialize)]
struct Prueba {
    nombre: String,
    errores: Vec<String>,
}

/// Corre las pruebas de `dir`/src y devuelve cuántas pasaron; con alguna fallida es un error que las detalla.
pub async fn probar(dir: &Path) -> Result<usize> {
    let trabajo = dir.join(super::TRABAJO);
    let salida = trabajo.join("pruebas");
    let mut archivos = Vec::new();
    buscar(&dir.join("src"), "", &mut archivos)?;
    archivos.sort();
    if archivos.is_empty() {
        bail!("no hay archivos *.test.js en {}", dir.join("src").display());
    }
    super::borrar(&salida)?;
    let binario = std::path::absolute(super::esbuild::obtener(&trabajo).await?)?;
    let estado = Command::new(&binario)
        .current_dir(dir)
        .args(archivos.iter().map(|a| format!("src/{a}")))
        .args(["src/pruebas.js", "--bundle", "--splitting", "--format=esm", "--outbase=src", "--log-level=warning"])
        .arg(format!("--outdir={}/pruebas", super::TRABAJO))
        .status()
        .with_context(|| format!("no se pudo ejecutar {}", binario.display()))?;
    if !estado.success() {
        bail!("esbuild no pudo compilar las pruebas ({estado})");
    }

    let escucha = TcpListener::bind("127.0.0.1:0")?;
    let url = format!("http://{}/__pruebas", escucha.local_addr()?);
    let (enviar, recibir) = mpsc::channel();
    let lista = serde_json::to_string(&archivos)?;
    std::thread::spawn(move || {
        for conexion in escucha.incoming().flatten() {
            let (enviar, lista, salida) = (enviar.clone(), lista.clone(), salida.clone());
            std::thread::spawn(move || {
                if let Err(e) = atender(conexion, &salida, &lista, &enviar) {
                    log::debug!("Pruebas: {e}");
                }
            });
        }
    });

    let perfil = std::path::absolute(trabajo.join(format!("chrome-{}", std::process::id())))?;
    let mut chrome = abrir_chrome(&perfil, &url)?;
    let recibido = recibir.recv_timeout(LIMITE);
    // El proceso abierto puede no ser el navegador (en Windows Chrome se relanza a sí mismo): se le pide cerrar y kill queda de respaldo.
    if let Err(e) = cerrar_chrome(&perfil) {
        log::debug!("Pruebas: no se pudo pedir a Chrome que cierre: {e}");
        let _ = chrome.kill();
    }
    let _ = chrome.wait();
    // Suelta los archivos del perfil unos instantes después de cerrar.
    let mut borrado = super::borrar(&perfil);
    for _ in 0..50 {
        if borrado.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
        borrado = super::borrar(&perfil);
    }
    if let Err(e) = borrado {
        log::warn!("Pruebas: quedó el perfil temporal de Chrome: {e:#}");
    }
    match recibido {
        Ok(cuerpo) => resumir(&serde_json::from_str::<Vec<Archivo>>(&cuerpo)?, archivos.len()),
        Err(RecvTimeoutError::Timeout) => bail!("Chrome no entregó resultados en {} s", LIMITE.as_secs()),
        Err(e) => Err(e.into()),
    }
}

fn buscar(dir: &Path, prefijo: &str, archivos: &mut Vec<String>) -> Result<()> {
    for e in std::fs::read_dir(dir).with_context(|| format!("no se pudo leer {}", dir.display()))? {
        let e = e?;
        let nombre = format!("{prefijo}{}", e.file_name().to_string_lossy());
        if e.file_type()?.is_dir() {
            buscar(&e.path(), &format!("{nombre}/"), archivos)?;
        } else if nombre.ends_with(".test.js") {
            archivos.push(nombre);
        }
    }
    Ok(())
}

fn resumir(resultados: &[Archivo], esperados: usize) -> Result<usize> {
    let mut fallos = String::new();
    let mut pasaron = 0;
    for a in resultados {
        if a.pruebas.is_empty() {
            fallos += &format!("\n✖ {}: no define pruebas", a.archivo);
        }
        for p in &a.pruebas {
            if p.errores.is_empty() {
                pasaron += 1;
            } else {
                fallos += &format!("\n✖ {} › {}\n    {}", a.archivo, p.nombre, p.errores.join("\n").replace('\n', "\n    "));
            }
        }
    }
    if resultados.len() != esperados {
        fallos += &format!("\n✖ corrieron {} de {esperados} archivos", resultados.len());
    }
    if !fallos.is_empty() {
        bail!("pruebas del frontend con fallos ({pasaron} pasaron):{fallos}");
    }
    Ok(pasaron)
}

fn abrir_chrome(perfil: &Path, url: &str) -> Result<Child> {
    let mut candidatos: Vec<PathBuf> = std::env::var_os("CHROME").filter(|v| !v.is_empty()).map(PathBuf::from).into_iter().collect();
    if candidatos.is_empty() {
        for raiz in ["ProgramFiles", "ProgramFiles(x86)", "LocalAppData"].iter().filter_map(std::env::var_os) {
            candidatos.push(Path::new(&raiz).join("Google/Chrome/Application/chrome.exe"));
            candidatos.push(Path::new(&raiz).join("Microsoft/Edge/Application/msedge.exe"));
        }
        candidatos.push("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome".into());
        candidatos.retain(|c| c.exists());
        candidatos.extend(["google-chrome", "chromium", "chromium-browser"].map(PathBuf::from));
    }
    for c in &candidatos {
        let hijo = Command::new(c)
            .args(["--headless=new", "--disable-gpu", "--no-first-run", "--no-default-browser-check", "--disable-extensions", "--window-size=1280,900", "--remote-debugging-port=0"])
            .arg(format!("--user-data-dir={}", perfil.display()))
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        match hijo {
            Ok(h) => return Ok(h),
            Err(e) => log::debug!("Pruebas: {}: {e}", c.display()),
        }
    }
    bail!("no se encontró Chrome, Edge ni Chromium: instale uno o ponga su ruta en la variable CHROME")
}

/// Envía Browser.close por el protocolo de depuración: un saludo WebSocket y un solo mensaje, con la dirección que Chrome deja en su perfil.
fn cerrar_chrome(perfil: &Path) -> Result<()> {
    let datos = std::fs::read_to_string(perfil.join("DevToolsActivePort"))?;
    let (puerto, ruta) = datos.trim().split_once('\n').context("DevToolsActivePort incompleto")?;
    let mut c = TcpStream::connect(("127.0.0.1", puerto.trim().parse::<u16>()?))?;
    c.set_read_timeout(Some(Duration::from_secs(10)))?;
    write!(
        c,
        "GET {} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dG9wd3gtcHJ1ZWJhcy0xNg==\r\nSec-WebSocket-Version: 13\r\n\r\n",
        ruta.trim(),
        puerto.trim()
    )?;
    let mut lector = BufReader::new(c.try_clone()?);
    let mut linea = String::new();
    lector.read_line(&mut linea)?;
    if !linea.contains(" 101 ") {
        bail!("respuesta inesperada: {}", linea.trim());
    }
    while linea.trim() != "" {
        linea.clear();
        lector.read_line(&mut linea)?;
    }
    // Trama de texto final, con máscara (obligatoria en el cliente) de ceros.
    let mensaje = br#"{"id":1,"method":"Browser.close"}"#;
    let mut trama = vec![0x81, 0x80 | mensaje.len() as u8, 0, 0, 0, 0];
    trama.extend_from_slice(mensaje);
    c.write_all(&trama)?;
    // Chrome corta la conexión al cerrar.
    let _ = lector.read_to_end(&mut Vec::new());
    Ok(())
}

/// Atiende una solicitud y cierra la conexión.
fn atender(mut conexion: TcpStream, salida: &Path, lista: &str, enviar: &mpsc::Sender<String>) -> Result<()> {
    conexion.set_read_timeout(Some(Duration::from_secs(10)))?;
    let mut lector = BufReader::new(conexion.try_clone()?);
    let mut linea = String::new();
    lector.read_line(&mut linea)?;
    let ruta = linea.split_whitespace().nth(1).unwrap_or("/").split('?').next().unwrap_or("/").to_string();
    let mut largo = 0;
    loop {
        let mut cabecera = String::new();
        if lector.read_line(&mut cabecera)? == 0 || cabecera.trim().is_empty() {
            break;
        }
        if let Some((_, v)) = cabecera.split_once(':').filter(|(k, _)| k.eq_ignore_ascii_case("content-length")) {
            largo = v.trim().parse()?;
        }
    }
    let (tipo, cuerpo) = match ruta.as_str() {
        "/__pruebas" => ("text/html; charset=utf-8", Some(PAGINA.into())),
        "/__marco" => ("text/html; charset=utf-8", Some(MARCO.into())),
        "/__archivos" => ("application/json", Some(lista.into())),
        "/__resultado" => {
            let mut datos = vec![0; largo];
            lector.read_exact(&mut datos)?;
            enviar.send(String::from_utf8(datos)?)?;
            ("text/plain", Some(Vec::new()))
        }
        r => ("text/javascript; charset=utf-8", archivo(salida, r)),
    };
    let estado = if cuerpo.is_some() { "200 OK" } else { "404 Not Found" };
    let cuerpo = cuerpo.unwrap_or_default();
    write!(conexion, "HTTP/1.1 {estado}\r\nContent-Type: {tipo}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", cuerpo.len())?;
    conexion.write_all(&cuerpo)?;
    Ok(())
}

/// Un módulo compilado; nada fuera de la carpeta de salida.
fn archivo(salida: &Path, ruta: &str) -> Option<Vec<u8>> {
    let relativa = Path::new(ruta.trim_start_matches('/'));
    let segura = ruta.ends_with(".js") && relativa.components().all(|c| matches!(c, Component::Normal(_)));
    segura.then(|| std::fs::read(salida.join(relativa)).ok()).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resultado(pruebas: &[(&str, &[&str])]) -> Archivo {
        let prueba = |(n, e): &(&str, &[&str])| Prueba { nombre: n.to_string(), errores: e.iter().map(|x| x.to_string()).collect() };
        Archivo { archivo: "a.test.js".into(), pruebas: pruebas.iter().map(prueba).collect() }
    }

    #[test]
    fn cuenta_las_que_pasan_y_detalla_las_que_fallan() {
        assert_eq!(resumir(&[resultado(&[("uno", &[]), ("dos", &[])])], 1).unwrap(), 2);
        let e = resumir(&[resultado(&[("uno", &[]), ("dos", &["roto"])])], 1).unwrap_err().to_string();
        assert!(e.contains("a.test.js › dos") && e.contains("roto") && e.contains("1 pasaron"));
    }

    #[test]
    fn un_archivo_sin_pruebas_o_sin_correr_es_un_fallo() {
        assert!(resumir(&[resultado(&[])], 1).is_err());
        assert!(resumir(&[resultado(&[("uno", &[])])], 2).is_err());
    }

    #[test]
    fn solo_sirve_modulos_de_la_carpeta_de_salida() {
        let t = tempfile::tempdir().unwrap();
        let salida = t.path().join("pruebas");
        std::fs::create_dir_all(salida.join("lib")).unwrap();
        std::fs::write(salida.join("lib/x.js"), "1").unwrap();
        std::fs::write(t.path().join("fuera.js"), "2").unwrap();
        assert_eq!(archivo(&salida, "/lib/x.js").unwrap(), b"1");
        assert!(archivo(&salida, "/../fuera.js").is_none());
        assert!(archivo(&salida, "/lib/otro.js").is_none());
    }

    #[test]
    fn encuentra_las_pruebas_en_subcarpetas() {
        let t = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(t.path().join("lib/x")).unwrap();
        for f in ["a.test.js", "a.js", "lib/x/b.test.js"] {
            std::fs::write(t.path().join(f), "").unwrap();
        }
        let mut v = Vec::new();
        buscar(t.path(), "", &mut v).unwrap();
        v.sort();
        assert_eq!(v, ["a.test.js", "lib/x/b.test.js"]);
    }
}
