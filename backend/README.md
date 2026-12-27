# Backend en Rust

Backend en Rust (crate `topwx`). Usa un `config.toml`, una base SQLite y los JSON de datos (`output/`) con los que genera el sitio
estático; los datos de Yahoo Finance salen de [rohoo](https://github.com/loc1263/rohoo).

## Requisitos

- [Rust](https://www.rust-lang.org/tools/install) 1.88 o superior (SQLite viene incluido: `rusqlite` con la biblioteca compilada dentro).
- Conexión a internet para las descargas.
- Para el Panel SP500 y el grafo, el contacto que exige la SEC («Nombre correo@dominio.com»): en `[panel.sec] user_agent` de `backend/config.local.toml` (no se versiona) o en la variable `SEC_USER_AGENT`, que manda sobre el archivo.

## Cómo ejecutarlo

Desde esta carpeta (las rutas del `config.toml` son relativas a ella):

```
cargo build --release                  # target/release/topwx (target/ está ignorada por git)
./target/release/topwx pipeline        # todo: momentum residual, ETFs, modelo por score, evaluador, JSON, sitio estático y limpieza
```

o sin compilar aparte: `cargo run --release -- pipeline`.

| Comando | Opciones |
|---|---|
| `topwx pipeline` | `[--no-cache] [--tests] [--jobs N] [--skip-...]` |
| `topwx momentum` | |
| `topwx etfq` | `[--top-n N]` |
| `topwx quant` | `[--no-cache]` |
| `topwx evaluator` | |
| `topwx visor` | |
| `topwx desviacion` | |
| `topwx sector` | |
| `topwx panel` | `[precios] [sec] [indicadores] [carteras] [analisis] [--simbolos A,B] [--limite N] [--anios N]` |
| `topwx export` | |
| `topwx site` | `[--out ../frontend] [--visor ...] [--report ...] [--evaluator ...] [--desviacion ...] [--sector ...] [--panel ...]` |
| `topwx web` | `[--dir ../frontend] [--base <subruta>] [--servir] [--puerto 4173] [--probar]` |
| `topwx grafo` | `[actualizar \| extraer <10k\|13f\|8k> [TICKER ...] \| calidad [fuente] \| unir] [--dir ../tools/grafo] [--salida ...]` |
| `topwx prune` | |

Todos aceptan `--config otro.toml` y `--help`. `--tests` corre `cargo test` antes del pipeline. El grafo no forma parte del
pipeline: lo actualiza `topwx grafo` (sin acción, descarga de la SEC, valida cada fuente y regenera `frontend/public/grafo/grafo.json`).

El pipeline deja los datos del sitio; `topwx web` arma con ellos `frontend/dist` (la subruta sale de `--base` o de la variable `SITE_BASE`). La primera
vez descarga esbuild a `frontend/.esbuild/`; la variable `ESBUILD` permite usar otro ejecutable.

La base y los logs quedan en `backend/data/` y `backend/log/`; el binario compilado, en `backend/target/`. Lo que se versiona
en git vive en `backend/history/`: el historial (`history.json`).

## Estructura

```
src/main.rs, commands.rs, cli.rs  punto de entrada: los comandos y sus opciones
src/config/       config.toml tipado (claves desconocidas = TOP-CFG-004) y los valores por defecto (defaults.toml, panel.toml)
src/errs.rs       catálogo de códigos TOP-XXX-NNN
src/logx.rs       log a archivo y a consola, y tablas de texto; console.rs, resumen del momentum y de cada etapa del Panel
src/db.rs         SQLite: migraciones (PRAGMA user_version) y metadatos de caché
src/repo/         todo el SQL del proyecto
src/yahoo.rs      rohoo con ritmo de requests, reintentos ante rate limit y clasificación de errores
src/market/       composición del S&P 500 (CSV + Wikipedia) y precios (el modelo por score)
src/momentum/     momentum residual: factores con ETF, señal 12-2 sobre residuos, selección con cupo por sector, pesos por inverso de la volatilidad (una cartera por `[[momentum.portfolios]]`) y seguimiento
src/etf.rs        score de momentum ajustado por riesgo de un ETF (lo usa etfq)
src/etfq/         ETFs de iShares, Vanguard, SPDR, Invesco y Schwab: momentum y calidad (TER y AUM)
src/quant/        scores de momentum, salud y técnico, Markowitz (puntos interiores) y el JSON del modelo
src/evaluator/    evaluador de empresas: análisis fundamental del S&P 500 (propio, solo usa rohoo y la lista de tickers)
src/desviacion/   canal de desviación estándar (regresión y bandas ±1..±4σ) del S&P 500, ETF e IPSA (propio, solo usa rohoo)
src/sector.rs     sectores: señal de rotación mensual y seguimiento de tendencia de los 11 ETF sectoriales SPDR (propio, solo usa rohoo)
src/panel/        Panel SP500: precios, fundamentales de la SEC, indicadores, carteras 13F y análisis (screening, riesgo, JSON del sitio)
src/visor/        visor: rendimientos, riesgo y comparación contra SPY de acciones grandes y ETFs (propio, solo usa rohoo)
src/grafo/        grafo de empresas tecnológicas: extractores de la SEC (10-K, 13F, 8-K), validación de calidad y unión de fuentes
src/report.rs     el JSON de datos (ETFs y modelo por score)
src/site/         datos del sitio (un JSON por página para la app Lit de ../frontend): Visor, Momentum, ETFs, Quant, Evaluador, Sectores, Panel SP500 y About
src/web/          arma el sitio estático en ../frontend/dist: compila con esbuild (versión fija, verificada por SHA-512), inyecta la CSP y lo sirve con --servir
src/xlsx.rs       escritor mínimo de archivos .xlsx (colores y formatos de número); lo usa el sitio
src/history.rs    historial de las carteras de momentum y de ETFs en JSON versionado (la base SQLite es solo caché)
src/testutil.rs   datos sintéticos para las pruebas
src/cleanup.rs    limpieza de caché vencida, precios fuera de la ventana y archivos en desuso
src/pipeline.rs   el pipeline completo
```

## Detalles de diseño

- **Sin reportes HTML.** El sitio los reemplaza; `output/` solo guarda los JSON de datos. El momentum imprime por consola su cartera y los cambios.
- **Descargas.** rohoo pide cada ticker por separado: precios con `chart_range` ajustado por splits y dividendos, acciones en
  circulación por cotizaciones en lote (con `info` de respaldo) y datos financieros por `info` + `fundamentals_timeseries`.
  Las requests salen a ≈25 por segundo como máximo y, ante rate limit, rohoo reintenta esperando 10, 20 y 40 s
  (`TOP-NET-006`).
- **Markowitz.** Cada cartera es la solución exacta de un programa cuadrático convexo (puntos interiores propios); con pesos
  empatados el orden puede cambiar.
- **Formato de los JSON.** Los números se escriben como los escribía el backend anterior (`1` y no `1.0`), para que los archivos que
  se versionan en git no cambien de texto sin que cambien los datos.
- `TOP-NET-007` cubre cualquier error de Yahoo.

## Rendimiento

- **SQLite en WAL con `synchronous=NORMAL`.** Sin esto, cada corrida guardada sería un `fsync`. La base sigue consistente ante
  cualquier corte; solo un corte de luz puede perder las últimas transacciones. Al lado del `.db` aparecen `-wal` y `-shm`
  mientras hay un comando abierto. Además: caché de 64 MB, archivo mapeado en memoria y temporales en RAM.
- **Carga parcial de precios** en `quant`: solo usa el último año, así que lee 450 días en vez de los 12 años.
- **Tickers sin acciones en circulación** (dados de baja): Yahoo no los informa; se anotan por el día en `meta` y no se
  vuelven a pedir en cada corrida (con `--no-cache` sí).

## Tests

```
cargo test
```

No usan la red: Yahoo y la SEC se simulan o se prueban solo sus partes puras. Los indicadores técnicos, la media exponencial con huecos,
el score de salud, la covarianza de Ledoit-Wolf y la frontera de Markowitz se comparan contra valores de referencia calculados con
herramientas estadísticas externas (`testdata/reference.json`).
