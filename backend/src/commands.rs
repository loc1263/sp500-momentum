// Los comandos del programa: cada uno define sus opciones, carga la configuración y llama al módulo que hace el trabajo.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::path::Path;

use anyhow::{bail, Result};
use topwx::cli::{self, flag, value, Flags, Opt, Parsed};
use topwx::config::{self, Config};
use topwx::{cleanup, console, desviacion, errs, etfq, evaluator, grafo, history, logx, momentum, panel, pipeline, quant, report, sector, site, visor, web, yahoo};

pub const NAMES: &[&str] = &["momentum", "etfq", "quant", "evaluator", "visor", "desviacion", "sector", "panel", "export", "site", "web", "grafo", "prune", "pipeline"];

pub async fn run(name: &str, args: &[String]) -> Result<()> {
    match name {
        "momentum" => run_momentum(args).await,
        "etfq" => run_etfq(args).await,
        "quant" => run_quant(args).await,
        "evaluator" => run_evaluator(args).await,
        "visor" => run_visor(args).await,
        "desviacion" => run_desviacion(args).await,
        "sector" => run_sector(args).await,
        "panel" => run_panel(args).await,
        "export" => run_export(args),
        "site" => run_site(args),
        "web" => run_web(args).await,
        "grafo" => run_grafo(args).await,
        "pipeline" => run_pipeline(args),
        "prune" => run_prune(args),
        _ => bail!("comando desconocido: {name}\nUso: topwx {{{}}} [opciones]", NAMES.join("|")),
    }
}

/// Lee las opciones del comando; `None` si se pidió la ayuda.
fn parse(name: &str, description: &str, opts: &[Opt], args: &[String]) -> Result<Option<Flags>> {
    Ok(match cli::parse(name, description, opts, args)? {
        Parsed::Run(f) => Some(f),
        Parsed::Help => None,
    })
}

/// Carga la configuración, abre el log y restaura el historial si la base está vacía.
fn start(path: &str) -> Result<Config> {
    open(path, true)
}

fn open(path: &str, restore: bool) -> Result<Config> {
    let (cfg, existed) = config::load(Path::new(path))?;
    logx::init(&logx::Options {
        dir: cfg.output.log_dir.clone(),
        debug_file: cfg.output.log_file.clone(),
        console_file: cfg.output.console_log.clone(),
        keep_days: cfg.output.log_days,
        max_mb: cfg.output.log_max_mb,
    });
    log::debug!("Comando: topwx {}", std::env::args().skip(1).collect::<Vec<_>>().join(" "));
    if existed {
        log::debug!("Configuración cargada desde {path}");
    } else {
        log::warn!("{}", errs::CFG_MISSING.msg(format!("No existe {path}, uso valores por defecto")));
    }
    if restore {
        history::restore(&cfg)?;
    }
    Ok(cfg)
}

/// Dentro del pipeline el JSON y el historial los escribe el paso «export», una sola vez y sin pisarse entre pasos paralelos.
fn export_standalone(cfg: &Config) -> Result<()> {
    if std::env::var_os(pipeline::NO_EXPORT_ENV).is_none() {
        report::export(cfg)?;
    }
    Ok(())
}

async fn new_yahoo(cfg: &Config) -> Result<rohoo::Client> {
    Ok(yahoo::new(&cfg.data.user_agent).await?)
}

async fn run_momentum(args: &[String]) -> Result<()> {
    let Some(f) = parse("momentum", "Momentum residual del S&P 500: señal t-12 a t-2 sobre residuos de factores, quintil superior y ponderación por inverso de la volatilidad", &[], args)? else { return Ok(()) };
    f.no_args()?;
    let cfg = start(&f.config())?;
    let y = new_yahoo(&cfg).await?;
    momentum::run(&cfg, y).await?;
    export_standalone(&cfg)?;
    Ok(())
}

async fn run_etfq(args: &[String]) -> Result<()> {
    const OPTS: &[Opt] = &[value("top-n", "Cuántos ETFs mostrar en la consola (default: [etfq] top_n del config)")];
    let Some(f) = parse("etfq", "ETFs de iShares, Vanguard, SPDR, Invesco y Schwab: momentum y calidad (TER y AUM)", OPTS, args)? else { return Ok(()) };
    f.no_args()?;
    let cfg = start(&f.config())?;
    let y = new_yahoo(&cfg).await?;
    etfq::run(&cfg, y, etfq::Options { top_n: f.get::<usize>("top-n")?.unwrap_or(0) }).await?;
    export_standalone(&cfg)?;
    Ok(())
}

async fn run_quant(args: &[String]) -> Result<()> {
    const OPTS: &[Opt] = &[flag("no-cache", "Vuelve a descargar precios, OHLCV y datos financieros en lugar de reutilizarlos")];
    let Some(f) = parse("quant", "Scores de momentum, salud financiera y técnico del S&P 500 y Markowitz del top", OPTS, args)? else { return Ok(()) };
    f.no_args()?;
    let cfg = start(&f.config())?;
    let y = new_yahoo(&cfg).await?;
    let payload = quant::run(&cfg, y, !f.flag("no-cache")).await?;
    let (title, headers, rows) = payload.summary();
    logx::out(&title);
    logx::table(&headers, &rows, 2);
    export_standalone(&cfg)?;
    Ok(())
}

async fn run_evaluator(args: &[String]) -> Result<()> {
    let Some(f) = parse("evaluator", "Evaluador de empresas: análisis fundamental de las acciones del S&P 500", &[], args)? else { return Ok(()) };
    f.no_args()?;
    let cfg = start(&f.config())?;
    let y = new_yahoo(&cfg).await?;
    let payload = evaluator::run(&cfg, y).await?;
    let (headers, rows) = payload.summary();
    logx::table(&headers, &rows, 1);
    Ok(())
}

async fn run_visor(args: &[String]) -> Result<()> {
    let Some(f) = parse("visor", "Visor: rendimientos, riesgo y comparación contra SPY de las acciones grandes y los ETFs de mayor AUM de EE. UU.", &[], args)? else { return Ok(()) };
    f.no_args()?;
    let cfg = start(&f.config())?;
    let y = new_yahoo(&cfg).await?;
    let payload = visor::run(&cfg, y).await?;
    let (headers, rows) = payload.table();
    logx::table(&headers, &rows, 1);
    Ok(())
}

async fn run_desviacion(args: &[String]) -> Result<()> {
    let Some(f) = parse("desviacion", "Canal de desviación estándar: regresión y bandas de ±1 a ±4σ del S&P 500, los ETF y el IPSA", &[], args)? else { return Ok(()) };
    f.no_args()?;
    let cfg = start(&f.config())?;
    let y = new_yahoo(&cfg).await?;
    desviacion::run(&cfg, y).await
}

async fn run_sector(args: &[String]) -> Result<()> {
    let Some(f) = parse("sector", "Sectores: señal de rotación mensual y seguimiento de tendencia de los 11 ETF sectoriales SPDR", &[], args)? else { return Ok(()) };
    f.no_args()?;
    let cfg = start(&f.config())?;
    let y = new_yahoo(&cfg).await?;
    let payload = sector::run(&cfg, y).await?;
    let (headers, rows) = payload.table();
    logx::table(&headers, &rows, 2);
    Ok(())
}

async fn run_panel(args: &[String]) -> Result<()> {
    const OPTS: &[Opt] = &[
        value("simbolos", "Solo estos símbolos, separados por coma (modo parcial: los archivos llevan el sufijo _parcial)"),
        value("limite", "Solo las primeras N empresas (o gestores) (modo parcial)"),
        value("anios", "Años de historia, en lugar de [panel.prices] y [panel.sec] years"),
    ];
    let desc = format!("Panel SP500: precios, SEC (fundamentales), indicadores, carteras 13F y análisis (JSON del sitio). Sin etapas corre todas: {}", panel::ETAPAS.join(", "));
    let Some(f) = parse("panel", &desc, OPTS, args)? else { return Ok(()) };
    let etapas = panel::elegir_etapas(&f.args)?;
    let mut o = panel::Opciones { limite: f.get::<usize>("limite")?.unwrap_or(0), anios: f.get::<i64>("anios")?.unwrap_or(0), ..Default::default() };
    for s in f.string("simbolos").split(',') {
        let s = s.trim().to_uppercase();
        if s.is_empty() {
            continue;
        }
        if !panel::simbolo_valido(&s) {
            bail!("símbolo no válido: {s:?}");
        }
        o.simbolos.push(s);
    }
    let cfg = start(&f.config())?;
    let y = new_yahoo(&cfg).await?;
    let (informes, res) = panel::datos(&cfg, y, &o, &etapas).await;
    for inf in &informes {
        console::etapa(&format!("Panel · {}: {} procesados, {} fallidos, {:.1} s", inf.etapa, inf.procesados, inf.fallidos.len(), inf.duracion.as_secs_f64()), &inf.detalle);
    }
    res
}

fn run_export(args: &[String]) -> Result<()> {
    let Some(f) = parse("export", "Exporta los resultados de SQLite a JSON para el sitio", &[], args)? else { return Ok(()) };
    f.no_args()?;
    report::export(&start(&f.config())?)?;
    Ok(())
}

fn run_site(args: &[String]) -> Result<()> {
    const OPTS: &[Opt] = &[
        value("visor", "JSON del Visor (default: [visor] output del config)"),
        value("report", "JSON del reporte: ETFs, modelo por score y About (default: [output] report_json del config)"),
        value("evaluator", "JSON del evaluador (default: [evaluator] output del config)"),
        value("desviacion", "Carpeta del canal de desviación estándar (default: [desviacion] output_dir del config)"),
        value("sector", "JSON de Sectores (default: [sector] output del config)"),
        value("momentum", "JSON del momentum residual (default: [momentum] output del config)"),
        value("panel", "Carpeta con los JSON del Panel SP500 (default: [panel] output_dir del config, subcarpeta web)"),
        value("out", "App del sitio donde se escriben los datos (public/data y public) (default ../frontend)"),
    ];
    let Some(f) = parse("site", "Genera los datos del sitio (un JSON por página para la app de frontend/) a partir de los JSON del backend", OPTS, args)? else { return Ok(()) };
    f.no_args()?;
    let cfg = open(&f.config(), false)?;
    let or = |name: &str, default: String| Some(f.string(name)).filter(|s| !s.is_empty()).unwrap_or(default);
    let paths = site::Paths {
        visor: or("visor", cfg.visor.output.clone()),
        report: or("report", cfg.output.report_json.clone()),
        evaluator: or("evaluator", cfg.evaluator.output.clone()),
        desviacion: or("desviacion", cfg.desviacion.output_dir.clone()),
        sector: or("sector", cfg.sector.output.clone()),
        momentum: or("momentum", cfg.momentum.output.clone()),
        panel: or("panel", Path::new(&cfg.panel.output_dir).join(panel::DIR_WEB).to_string_lossy().into_owned()),
    };
    let out = or("out", "../frontend".into());
    let inputs = site::load_inputs(&paths)?;
    let dir = site::build(&inputs, Path::new(&out))?;
    log::info!("Datos del sitio generados: {} (para armar el sitio: topwx web --dir {out})", dir.display());
    Ok(())
}

async fn run_web(args: &[String]) -> Result<()> {
    const OPTS: &[Opt] = &[
        value("dir", "Carpeta de la app del sitio (default ../frontend)"),
        value("base", "Subruta donde se publica, p. ej. /repositorio (default: la variable SITE_BASE, o la raíz)"),
        flag("servir", "Después de armarlo lo sirve en este equipo, para verlo en el navegador (Ctrl+C para terminar)"),
        value("puerto", "Puerto de --servir (default 4173)"),
        flag("probar", "Solo corre las pruebas del frontend en Chrome sin ventana (o en el navegador de la variable CHROME); no arma el sitio"),
    ];
    let Some(f) = parse("web", "Arma el sitio estático en frontend/dist: compila la app con esbuild y copia los datos que dejó topwx site", OPTS, args)? else { return Ok(()) };
    f.no_args()?;
    open(&f.config(), false)?;
    let or = |name: &str, default: String| Some(f.string(name)).filter(|s| !s.is_empty()).unwrap_or(default);
    let dir = or("dir", "../frontend".into());
    if f.flag("probar") {
        let n = web::probar(Path::new(&dir)).await?;
        log::info!("Pruebas del frontend: {n} de {n} pasaron");
        return Ok(());
    }
    let base = web::normalizar_base(&or("base", std::env::var("SITE_BASE").unwrap_or_default()));
    if f.flag("servir") && base != "/" {
        bail!("--servir solo muestra el sitio en la raíz: quite --base o la variable SITE_BASE");
    }
    let paginas = web::armar(Path::new(&dir), &base).await?;
    log::info!("Sitio armado: {dir}/dist ({paginas} páginas, base {base})");
    if f.flag("servir") {
        let puerto = f.get::<u16>("puerto")?.unwrap_or(4173);
        log::info!("Sitio en http://localhost:{puerto}/ (Ctrl+C para terminar)");
        web::servir(Path::new(&dir), puerto).await?;
    }
    Ok(())
}

async fn run_grafo(args: &[String]) -> Result<()> {
    const OPTS: &[Opt] = &[
        value("dir", "Carpeta con los datos del grafo: ciks, enlaces, referencias de calidad y cachés (default ../tools/grafo)"),
        value("salida", "JSON del grafo que lee el sitio (default ../frontend/public/grafo/grafo.json)"),
        flag("aceptar-base", "En la actualización, fija como referencia de calidad las métricas de esta corrida"),
        flag("aceptar", "En «calidad», fija como referencia de calidad las métricas de la fuente"),
    ];
    let desc = "Grafo de empresas tecnológicas. Sin acción actualiza todo (extrae de la SEC, valida y regenera el JSON). Acciones:         actualizar | extraer <10k|13f|8k> [TICKER ...] | calidad [10k|13f|8k] | unir";
    let Some(f) = parse("grafo", desc, OPTS, args)? else { return Ok(()) };
    let or = |name: &str, default: &str| Some(f.string(name)).filter(|s| !s.is_empty()).unwrap_or_else(|| default.to_string());
    let cfg = open(&f.config(), false)?;
    let rutas = grafo::Rutas { dir: or("dir", "../tools/grafo").into(), salida: or("salida", "../frontend/public/grafo/grafo.json").into(), contacto: cfg.panel.sec.contact() };
    let (accion, resto) = f.args.split_first().map_or(("actualizar", &[][..]), |(a, r)| (a.as_str(), r));
    match accion {
        "actualizar" => grafo::actualizar(&rutas, f.flag("aceptar-base")).await,
        "extraer" => {
            let Some((fuente, tickers)) = resto.split_first() else { bail!("uso: topwx grafo extraer <10k|13f|8k> [TICKER ...]") };
            grafo::extraer(&rutas, fuente, tickers).await
        }
        "calidad" => grafo::evaluar(&rutas, resto.first().map_or("10k", String::as_str), f.flag("aceptar")),
        "unir" => grafo::unir(&rutas),
        otra => bail!("acción desconocida: {otra} (actualizar, extraer, calidad o unir)"),
    }
}

fn run_pipeline(args: &[String]) -> Result<()> {
    const OPTS: &[Opt] = &[
        flag("no-cache", "Vuelve a descargar todo en lugar de actualizar"),
        flag("tests", "Corre los tests antes del pipeline"),
        value("jobs", "Pasos que corren a la vez (default 4; 1 = uno tras otro). Cada paso mantiene su propio ritmo hacia Yahoo"),
        flag("skip-momentum", "Omite el momentum residual"),
        flag("skip-etfq", "Omite los ETFs por gestora"),
        flag("skip-quant", "Omite el modelo por score (scores y Markowitz)"),
        flag("skip-evaluator", "Omite el evaluador de empresas"),
        flag("skip-visor", "Omite el visor de acciones grandes y ETFs"),
        flag("skip-desviacion", "Omite el canal de desviación estándar"),
        flag("skip-sector", "Omite la página Sectores"),
        flag("skip-panel", "Omite el Panel SP500"),
        flag("skip-site", "Omite la generación de los datos del sitio"),
        flag("skip-prune", "Omite la limpieza final de datos y reportes viejos"),
    ];
    let Some(f) = parse("pipeline", "Proceso completo: momentum residual, ETFs, modelo por score, evaluador, visor, desviación, sectores, panel, exportación, sitio y limpieza", OPTS, args)? else { return Ok(()) };
    f.no_args()?;
    let cfg = open(&f.config(), false)?;
    let o = pipeline::Options {
        config: f.config(),
        no_cache: f.flag("no-cache"),
        tests: f.flag("tests"),
        jobs: f.get::<usize>("jobs")?.unwrap_or(pipeline::DEFAULT_JOBS).max(1),
        skip_momentum: f.flag("skip-momentum"),
        skip_etfq: f.flag("skip-etfq"),
        skip_quant: f.flag("skip-quant"),
        skip_evaluator: f.flag("skip-evaluator"),
        skip_visor: f.flag("skip-visor"),
        skip_desviacion: f.flag("skip-desviacion"),
        skip_sector: f.flag("skip-sector"),
        skip_panel: f.flag("skip-panel"),
        skip_site: f.flag("skip-site"),
        skip_prune: f.flag("skip-prune"),
    };
    let me = std::env::current_exe()?.to_string_lossy().into_owned();
    match pipeline::run(&cfg, &o, &me) {
        0 => Ok(()),
        code => std::process::exit(code),
    }
}

fn run_prune(args: &[String]) -> Result<()> {
    let Some(f) = parse("prune", "Borra datos viejos de la base y de la caché de precios para no llenar el disco", &[], args)? else { return Ok(()) };
    f.no_args()?;
    let cfg = start(&f.config())?;
    let rows = cleanup::run(&cfg)?;
    let table: Vec<Vec<String>> = rows
        .iter()
        .map(|r| {
            let mut c = r.name.chars();
            let name = c.next().map(|h| h.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default();
            vec![name, r.n.to_string()]
        })
        .collect();
    logx::table(&["Datos".to_string(), "Borrados".to_string()], &table, 1);
    Ok(())
}
