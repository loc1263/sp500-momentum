// Punto de entrada de topwx: `topwx <comando> [opciones]`.
//
// Comandos: momentum, etfq, quant, evaluator, visor, desviacion, sector, panel, export, site, web, grafo, prune y pipeline.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

mod commands;

use std::process::ExitCode;

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((name, rest)) = args.split_first() else {
        eprintln!("Uso: topwx {{{}}} [opciones]  (--help en cada comando)", commands::NAMES.join("|"));
        return ExitCode::from(2);
    };
    match commands::run(name, rest).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Error: {e:#}");
            ExitCode::FAILURE
        }
    }
}
