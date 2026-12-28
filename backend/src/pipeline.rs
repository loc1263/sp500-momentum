// Proceso completo: tests (opcional) -> ETFs por gestora -> visor -> modelo por score -> Panel SP500 -> momentum residual -> canal
// de desviación -> evaluador -> sectores -> exportación -> datos del sitio -> limpieza de lo viejo.
//
// Cada paso es un comando (`topwx <comando>`) que se ejecuta en su propio proceso. Los pasos que no dependen entre sí corren a la vez (hasta
// `jobs`); la exportación, el sitio y la limpieza esperan a todos los demás. Si un paso obligatorio falla, no se lanzan más y se espera a los
// que ya corren; los opcionales fallan sin cortar el pipeline. Al final, los opcionales fallidos y las métricas vacías (calidad.rs) quedan en
// `avisos.txt`, junto al reporte: el workflow publica igual y termina en rojo.
// Los parámetros del momentum residual salen de config.toml ([momentum]).
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::config::Config;
use crate::{calidad, errs, logx};

pub const DEFAULT_JOBS: usize = 4;
/// Variable que los pasos leen para no escribir el JSON ni el historial: lo hace el paso «export».
pub const NO_EXPORT_ENV: &str = "TOPWX_SIN_EXPORT";

#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub id: &'static str,
    pub name: String,
    pub cmd: Vec<String>,
    pub optional: bool,
    /// Pasos que deben terminar antes (por id).
    pub after: Vec<&'static str>,
}

#[derive(Debug, Clone, Default)]
pub struct Options {
    pub config: String,
    pub no_cache: bool,
    pub tests: bool,
    pub jobs: usize,
    pub skip_momentum: bool,
    pub skip_quant: bool,
    pub skip_evaluator: bool,
    pub skip_visor: bool,
    pub skip_desviacion: bool,
    pub skip_sector: bool,
    pub skip_panel: bool,
    pub skip_etfq: bool,
    pub skip_site: bool,
    pub skip_prune: bool,
}

/// «5 min 47 s» (o «47 s» si no llega al minuto).
pub fn minutes_seconds(d: Duration) -> String {
    let secs = d.as_secs_f64().round() as u64;
    if secs < 60 {
        format!("{secs} s")
    } else {
        format!("{} min {} s", secs / 60, secs % 60)
    }
}

/// Los pasos van de más largo a más corto para que, con pocos hilos, los lentos arranquen primero.
pub fn build_steps(_cfg: &Config, o: &Options, me: &str) -> Vec<Step> {
    let cmd = |name: &str, extra: Vec<String>| {
        let mut c = vec![me.to_string(), name.to_string(), "--config".to_string(), o.config.clone()];
        c.extend(extra);
        c
    };
    let nc = || if o.no_cache { vec!["--no-cache".to_string()] } else { vec![] };
    let base: Vec<&'static str> = if o.tests { vec!["tests"] } else { vec![] };
    let mut steps: Vec<Step> = vec![];
    let add = |steps: &mut Vec<Step>, id: &'static str, name: &str, cmd: Vec<String>, optional: bool, deps: &[&'static str]| {
        let mut after = base.clone();
        after.extend(deps.iter().filter(|d| steps.iter().any(|s| s.id == **d)));
        steps.push(Step { id, name: name.into(), cmd, optional, after });
    };
    if o.tests {
        steps.push(Step { id: "tests", name: "Tests".into(), cmd: vec!["cargo".into(), "test".into()], optional: false, after: vec![] });
    }
    if !o.skip_etfq {
        add(&mut steps, "etfq", "ETFs por gestora: momentum y calidad (TER y AUM)", cmd("etfq", vec![]), false, &[]);
    }
    if !o.skip_visor {
        add(&mut steps, "visor", "Visor: rendimientos y riesgo de acciones grandes y ETFs", cmd("visor", vec![]), true, &[]);
    }
    if !o.skip_quant {
        add(&mut steps, "quant", "Modelo por score: scores de momentum, salud y técnico, y Markowitz", cmd("quant", nc()), false, &[]);
    }
    if !o.skip_panel {
        add(&mut steps, "panel", "Panel SP500: precios, SEC, indicadores, carteras 13F y análisis", cmd("panel", vec![]), true, &[]);
    }
    if !o.skip_momentum {
        add(&mut steps, "momentum", "Momentum residual: señal 12-2, quintil superior y pesos por inverso de la volatilidad", cmd("momentum", vec![]), false, &[]);
    }
    if !o.skip_desviacion {
        add(&mut steps, "desviacion", "Desviación estándar: canales del S&P 500, ETF e IPSA", cmd("desviacion", vec![]), true, &["etfq"]);
    }
    if !o.skip_evaluator {
        add(&mut steps, "evaluator", "Evaluador de empresas: análisis fundamental del S&P 500", cmd("evaluator", vec![]), false, &["quant"]);
    }
    if !o.skip_sector {
        add(&mut steps, "sector", "Sectores: señal de rotación y tendencia de los ETF sectoriales", cmd("sector", vec![]), true, &[]);
    }
    let all: Vec<&'static str> = steps.iter().map(|s| s.id).collect();
    steps.push(Step { id: "export", name: "Exportar JSON para el sitio".into(), cmd: cmd("export", vec![]), optional: false, after: all });
    let mut last = "export";
    for (skip, id, name) in [(o.skip_site, "site", "Generar los datos del sitio (JSON para la app web)"), (o.skip_prune, "prune", "Limpieza de datos y reportes viejos")] {
        if !skip {
            steps.push(Step { id, name: name.into(), cmd: cmd(id, vec![]), optional: false, after: vec![last] });
            last = id;
        }
    }
    steps
}

/// Un aviso por línea; el archivo no existe si la última corrida no dejó avisos.
fn avisos_path(cfg: &Config) -> PathBuf {
    Path::new(&cfg.output.report_json).with_file_name("avisos.txt")
}

fn guardar_avisos(path: &Path, avisos: &[String]) -> std::io::Result<()> {
    if avisos.is_empty() {
        return match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    std::fs::write(path, avisos.join("\n") + "\n")
}

struct Outcome {
    code: i32,
    took: Duration,
}

/// Corre un paso. En paralelo captura su salida (stdout y stderr por el mismo canal) para imprimirla entera al terminar.
fn run_step(s: &Step, capture: bool) -> (i32, String) {
    let mut c = Command::new(&s.cmd[0]);
    c.args(&s.cmd[1..]).env(NO_EXPORT_ENV, "1");
    if !capture {
        return match c.status() {
            Ok(st) => (st.code().unwrap_or(1), String::new()),
            Err(e) => {
                eprintln!("{e}");
                (1, String::new())
            }
        };
    }
    c.env(logx::NO_MIRROR_ENV, "1").stdin(Stdio::null());
    if logx::color_enabled() {
        c.env(logx::FORCE_COLOR_ENV, "1");
    }
    let spawned = std::io::pipe().and_then(|(mut rd, wr)| {
        c.stdout(wr.try_clone()?).stderr(wr);
        let mut child = c.spawn()?;
        drop(c);
        let mut buf = Vec::new();
        rd.read_to_end(&mut buf)?;
        Ok((child.wait()?, buf))
    });
    match spawned {
        Ok((st, buf)) => (st.code().unwrap_or(1), String::from_utf8_lossy(&buf).into_owned()),
        Err(e) => (1, format!("{e}")),
    }
}

/// Corre los pasos respetando sus dependencias y escribe el resumen; devuelve el código de salida del pipeline.
pub fn run(cfg: &Config, o: &Options, me: &str) -> i32 {
    let steps = build_steps(cfg, o, me);
    let jobs = o.jobs.max(1);
    let n = steps.len();
    logx::out(&format!("Pipeline: {n} pasos, hasta {jobs} a la vez\n"));
    let start = Instant::now();
    let mut results: Vec<Option<Outcome>> = (0..n).map(|_| None).collect();
    let mut launched = vec![false; n];
    let (mut running, mut finished, mut aborted) = (0usize, 0usize, false);
    let (tx, rx) = mpsc::channel::<(usize, i32, Duration, String)>();
    loop {
        if !aborted {
            for i in 0..n {
                if running >= jobs {
                    break;
                }
                let ready = !launched[i] && steps[i].after.iter().all(|a| steps.iter().position(|s| s.id == *a).is_some_and(|j| results[j].is_some()));
                if !ready {
                    continue;
                }
                launched[i] = true;
                running += 1;
                if jobs == 1 {
                    logx::section(&format!("[{}/{n}] {}", finished + 1, steps[i].name));
                } else {
                    logx::out(&logx::paint(&format!("▶ {}", steps[i].name), logx::DIM));
                }
                let (step, tx) = (steps[i].clone(), tx.clone());
                std::thread::spawn(move || {
                    let t0 = Instant::now();
                    let (code, out) = run_step(&step, jobs > 1);
                    let _ = tx.send((i, code, t0.elapsed(), out));
                });
            }
        }
        if running == 0 {
            break;
        }
        let Ok((i, code, took, out)) = rx.recv() else { break };
        running -= 1;
        finished += 1;
        if jobs > 1 {
            logx::section(&format!("[{finished}/{n}] {} · {}", steps[i].name, minutes_seconds(took)));
            for l in out.lines() {
                logx::out(l);
            }
        }
        if code != 0 {
            if steps[i].optional {
                eprintln!("\nFALLÓ el paso opcional «{}» (código {code}). El pipeline sigue sin él.", steps[i].name);
            } else {
                eprintln!("\nFALLÓ el paso «{}» (código {code}). No se lanzan más pasos.", steps[i].name);
                aborted = true;
            }
        }
        results[i] = Some(Outcome { code, took });
    }

    logx::section("RESUMEN");
    let mut failed = false;
    let rows: Vec<Vec<String>> = steps
        .iter()
        .zip(&results)
        .map(|(s, r)| match r {
            Some(r) => {
                let state = match (r.code != 0, s.optional) {
                    (true, true) => logx::paint("FALLÓ (opcional, se siguió)", logx::WARN),
                    (true, false) => {
                        failed = true;
                        logx::paint("FALLÓ", logx::ERROR)
                    }
                    _ => logx::paint("OK", logx::OK),
                };
                vec![s.name.clone(), state, format!("{:.0}", r.took.as_secs_f64())]
            }
            None => vec![s.name.clone(), "omitido".to_string(), "-".to_string()],
        })
        .collect();
    logx::table(&["Paso".to_string(), "Estado".to_string(), "Segundos".to_string()], &rows, 2);
    logx::out(&format!("Total: {}", minutes_seconds(start.elapsed())));
    if !aborted {
        let mut avisos = vec![];
        for (s, r) in steps.iter().zip(&results) {
            match r {
                Some(r) if r.code != 0 => avisos.push(format!("Falló el paso opcional «{}»", s.name)),
                Some(_) => avisos.extend(calidad::revisar_paso(s.id, cfg)),
                None => {}
            }
        }
        for a in &avisos {
            logx::out(&logx::paint(&errs::PIP_AVISO.msg(a), logx::WARN));
        }
        if let Err(e) = guardar_avisos(&avisos_path(cfg), &avisos) {
            eprintln!("No se pudo escribir {}: {e}", avisos_path(cfg).display());
            failed = true;
        }
    }
    i32::from(failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_warnings_file_only_exists_when_there_are_warnings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("avisos.txt");
        guardar_avisos(&path, &[]).unwrap();
        guardar_avisos(&path, &["uno".into(), "dos".into()]).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "uno\ndos\n");
        guardar_avisos(&path, &[]).unwrap();
        assert!(!path.exists());
    }

    fn ids(steps: &[Step]) -> Vec<&str> {
        steps.iter().map(|s| s.id).collect()
    }

    fn step<'a>(steps: &'a [Step], id: &str) -> &'a Step {
        steps.iter().find(|s| s.id == id).expect("paso")
    }

    fn opts() -> Options {
        Options { config: "c.toml".into(), jobs: 4, ..Default::default() }
    }

    #[test]
    fn the_default_pipeline_has_every_step_and_the_tail_waits_for_all() {
        let steps = build_steps(&Config::default(), &opts(), "topwx");
        assert_eq!(ids(&steps), ["etfq", "visor", "quant", "panel", "momentum", "desviacion", "evaluator", "sector", "export", "site", "prune"]);
        assert_eq!(steps.iter().filter(|s| s.optional).count(), 4);
        assert!(!step(&steps, "evaluator").optional);
        assert_eq!(step(&steps, "momentum").cmd, ["topwx", "momentum", "--config", "c.toml"]);
        assert_eq!(step(&steps, "export").after.len(), 8);
        assert_eq!((step(&steps, "site").after.clone(), step(&steps, "prune").after.clone()), (vec!["export"], vec!["site"]));
        assert_eq!(steps.last().unwrap().cmd, ["topwx", "prune", "--config", "c.toml"]);
    }

    #[test]
    fn steps_that_read_another_steps_data_wait_for_it() {
        let steps = build_steps(&Config::default(), &opts(), "topwx");
        assert_eq!(step(&steps, "desviacion").after, ["etfq"]);
        assert_eq!(step(&steps, "evaluator").after, ["quant"]);
        assert!(step(&steps, "etfq").after.is_empty() && step(&steps, "panel").after.is_empty() && step(&steps, "visor").after.is_empty());
        let o = Options { skip_etfq: true, skip_quant: true, ..opts() };
        let steps = build_steps(&Config::default(), &o, "topwx");
        assert!(step(&steps, "desviacion").after.is_empty() && step(&steps, "evaluator").after.is_empty());
    }

    #[test]
    fn no_cache_goes_to_the_steps_that_download_prices_and_skips_remove_steps() {
        let o = Options { no_cache: true, skip_etfq: true, skip_visor: true, skip_desviacion: true, skip_sector: true, skip_panel: true, skip_evaluator: true, skip_site: true, skip_prune: true, ..opts() };
        let steps = build_steps(&Config::default(), &o, "topwx");
        assert_eq!(ids(&steps), ["quant", "momentum", "export"]);
        assert_eq!(step(&steps, "quant").cmd, ["topwx", "quant", "--config", "c.toml", "--no-cache"]);
    }

    #[test]
    fn tests_run_first_and_everything_waits_for_them() {
        let o = Options { tests: true, skip_momentum: true, ..opts() };
        let steps = build_steps(&Config::default(), &o, "topwx");
        assert_eq!(steps[0], Step { id: "tests", name: "Tests".into(), cmd: vec!["cargo".into(), "test".into()], optional: false, after: vec![] });
        assert!(steps[1..].iter().filter(|s| !["site", "prune"].contains(&s.id)).all(|s| s.after.contains(&"tests")));
    }

    #[test]
    fn durations_read_as_minutes_and_seconds() {
        assert_eq!((minutes_seconds(Duration::from_secs(47)), minutes_seconds(Duration::from_secs(347)), minutes_seconds(Duration::from_millis(59_600))), ("47 s".into(), "5 min 47 s".into(), "1 min 0 s".into()));
    }
}
