// Proceso completo: tests (opcional) -> Top actual de cada universo -> ETFs por gestora -> modelo por score -> evaluador -> visor -> canal
// de desviación -> sectores -> Panel SP500 -> exportación -> datos del sitio -> limpieza de lo viejo.
//
// Cada paso es un comando (`topwx <comando>`) que se ejecuta en su propio proceso; si uno falla, el pipeline se corta, salvo los opcionales.
// Plazo y universos del Top actual salen de config.toml ([actual] months, [universe] sweep_min_cap_billions).
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::process::Command;
use std::time::{Duration, Instant};

use crate::config::Config;
use crate::{gojson, logx};

const SECTION_WIDTH: usize = 78;

#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub name: String,
    pub cmd: Vec<String>,
    pub optional: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Options {
    pub config: String,
    pub no_cache: bool,
    pub tests: bool,
    pub skip_actual: bool,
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

fn universe_args(level: f64) -> Vec<String> {
    if level == 0.0 {
        vec![]
    } else {
        vec!["--min-cap-billions".into(), gojson::fixed(level)]
    }
}

pub fn build_steps(cfg: &Config, o: &Options, me: &str) -> Vec<Step> {
    let mut pending_no_cache = o.no_cache;
    let mut cache = || if std::mem::take(&mut pending_no_cache) { vec!["--no-cache".to_string()] } else { vec![] };
    let cmd = |name: &str, extra: Vec<String>| {
        let mut c = vec![me.to_string(), name.to_string(), "--config".to_string(), o.config.clone()];
        c.extend(extra);
        c
    };
    let step = |name: &str, cmd: Vec<String>, optional: bool| Step { name: name.into(), cmd, optional };
    let mut steps = vec![];
    if o.tests {
        steps.push(step("Tests", vec!["cargo".into(), "test".into()], false));
    }
    if !o.skip_actual {
        for level in &cfg.universe.sweep_min_cap_billions {
            let label = if *level == 0.0 { "índice completo".to_string() } else { format!("cap. >= US$ {} B", gojson::fixed(*level)) };
            let mut extra = cache();
            extra.extend(universe_args(*level));
            steps.push(step(&format!("Top actual - {label}"), cmd("actual", extra), false));
        }
    }
    if !o.skip_etfq {
        steps.push(step("ETFs por gestora: momentum y calidad (TER y AUM)", cmd("etfq", vec![]), false));
    }
    if !o.skip_quant {
        steps.push(step("Modelo por score: scores de momentum, salud y técnico, y Markowitz", cmd("quant", cache()), false));
    }
    if !o.skip_evaluator {
        steps.push(step("Evaluador de empresas: análisis fundamental del S&P 500", cmd("evaluator", vec![]), true));
    }
    if !o.skip_visor {
        steps.push(step("Visor: rendimientos y riesgo de acciones grandes y ETFs", cmd("visor", vec![]), true));
    }
    if !o.skip_desviacion {
        steps.push(step("Desviación estándar: canales del S&P 500, ETF e IPSA", cmd("desviacion", vec![]), true));
    }
    if !o.skip_sector {
        steps.push(step("Sectores: señal de rotación y tendencia de los ETF sectoriales", cmd("sector", vec![]), true));
    }
    if !o.skip_panel {
        steps.push(step("Panel SP500: precios, SEC, indicadores, carteras 13F y análisis", cmd("panel", vec![]), true));
    }
    steps.push(step("Exportar JSON para el sitio", cmd("export", vec![]), false));
    if !o.skip_site {
        steps.push(step("Generar los datos del sitio (JSON para la app Vue)", cmd("site", vec![]), false));
    }
    if !o.skip_prune {
        steps.push(step("Limpieza de datos y reportes viejos", cmd("prune", vec![]), false));
    }
    steps
}

struct Outcome {
    name: String,
    code: i32,
    took: Duration,
    optional: bool,
}

fn run_step(s: &Step) -> i32 {
    match Command::new(&s.cmd[0]).args(&s.cmd[1..]).status() {
        Ok(st) => st.code().unwrap_or(1),
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

/// Corre los pasos en orden y escribe el resumen; devuelve el código de salida del pipeline.
pub fn run(cfg: &Config, o: &Options, me: &str) -> i32 {
    let steps = build_steps(cfg, o, me);
    logx::out(&format!("Pipeline: {} pasos\n", steps.len()));
    let start = Instant::now();
    let mut results: Vec<Outcome> = vec![];
    for (i, s) in steps.iter().enumerate() {
        if i > 0 {
            logx::out("");
        }
        logx::banner(&format!("[{}/{}] {}", i + 1, steps.len(), s.name), SECTION_WIDTH);
        logx::out("");
        let t0 = Instant::now();
        let code = run_step(s);
        results.push(Outcome { name: s.name.clone(), code, took: t0.elapsed(), optional: s.optional });
        if code != 0 && s.optional {
            eprintln!("\nFALLÓ el paso opcional «{}» (código {code}). El pipeline sigue sin él.", s.name);
            continue;
        }
        if code != 0 {
            eprintln!("\nFALLÓ el paso «{}» (código {code}). Se corta el pipeline.", s.name);
            break;
        }
    }

    logx::out("");
    logx::banner("RESUMEN", SECTION_WIDTH);
    logx::out("");
    let mut failed = false;
    let mut rows: Vec<Vec<String>> = results
        .iter()
        .map(|r| {
            let state = match (r.code != 0, r.optional) {
                (true, true) => "FALLÓ (opcional, se siguió)",
                (true, false) => {
                    failed = true;
                    "FALLÓ"
                }
                _ => "OK",
            };
            vec![r.name.clone(), state.to_string(), format!("{:.0}", r.took.as_secs_f64())]
        })
        .collect();
    rows.extend(steps[results.len()..].iter().map(|s| vec![s.name.clone(), "omitido".to_string(), "-".to_string()]));
    logx::table(&["Paso".to_string(), "Estado".to_string(), "Segundos".to_string()], &rows, 2);
    logx::out(&format!("Total: {}", minutes_seconds(start.elapsed())));
    i32::from(failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(steps: &[Step]) -> Vec<&str> {
        steps.iter().map(|s| s.name.as_str()).collect()
    }

    fn cfg() -> Config {
        let mut c = Config::default();
        c.universe.sweep_min_cap_billions = vec![0.0, 200.0];
        c
    }

    #[test]
    fn the_default_pipeline_runs_every_step_in_order() {
        let o = Options { config: "c.toml".into(), ..Default::default() };
        let steps = build_steps(&cfg(), &o, "topwx");
        assert_eq!(steps.len(), 12);
        assert_eq!(steps[0].name, "Top actual - índice completo");
        assert_eq!(steps[1].name, "Top actual - cap. >= US$ 200 B");
        assert_eq!(steps[1].cmd, ["topwx", "actual", "--config", "c.toml", "--min-cap-billions", "200"]);
        assert_eq!(names(&steps)[2..5], ["ETFs por gestora: momentum y calidad (TER y AUM)", "Modelo por score: scores de momentum, salud y técnico, y Markowitz", "Evaluador de empresas: análisis fundamental del S&P 500"]);
        assert_eq!(steps.iter().filter(|s| s.optional).count(), 5);
        assert_eq!(steps.last().unwrap().cmd, ["topwx", "prune", "--config", "c.toml"]);
    }

    #[test]
    fn no_cache_goes_only_to_the_first_step_that_downloads_and_skips_remove_steps() {
        let o = Options { config: "c.toml".into(), no_cache: true, skip_etfq: true, skip_visor: true, skip_desviacion: true, skip_sector: true, skip_panel: true, skip_evaluator: true, skip_site: true, skip_prune: true, ..Default::default() };
        let steps = build_steps(&cfg(), &o, "topwx");
        assert_eq!(steps[0].cmd, ["topwx", "actual", "--config", "c.toml", "--no-cache"]);
        assert_eq!(steps[1].cmd, ["topwx", "actual", "--config", "c.toml", "--min-cap-billions", "200"]);
        assert_eq!(steps[2].cmd, ["topwx", "quant", "--config", "c.toml"]);
        assert_eq!(names(&steps)[3], "Exportar JSON para el sitio");
        assert_eq!(steps.len(), 4);
        let o = Options { config: "c.toml".into(), tests: true, skip_actual: true, ..Default::default() };
        assert_eq!(build_steps(&cfg(), &o, "topwx")[0], Step { name: "Tests".into(), cmd: vec!["cargo".into(), "test".into()], optional: false });
    }

    #[test]
    fn durations_read_as_minutes_and_seconds() {
        assert_eq!((minutes_seconds(Duration::from_secs(47)), minutes_seconds(Duration::from_secs(347)), minutes_seconds(Duration::from_millis(59_600))), ("47 s".into(), "5 min 47 s".into(), "1 min 0 s".into()));
    }
}
