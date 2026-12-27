# sp500-momentum

**Momentum y Scores.** Estrategia de momentum residual sobre el S&P 500: cada mes se eligen las acciones que más subieron
entre 12 y 2 meses atrás una vez descontado lo que explican el mercado, el tamaño y el valor, y se ponderan por el inverso de
su volatilidad (carteras de 10 y de 20 acciones). El proyecto muestra qué elegiría hoy esa estrategia en un sitio web
estático, con cada tabla descargable en CSV. Además rankea ETFs y acciones con un modelo por score, para EE. UU.

**Ver el sitio: https://loc1263.github.io/sp500-momentum/** (se actualiza solo cada día hábil).

> **Aviso:** es una herramienta de análisis, no una recomendación de inversión. No incluye comisiones ni impuestos y tiene
> sesgos de datos (ver [Limitaciones](TECHNICAL.md#limitaciones)).

## Qué incluye

La barra de pestañas tiene nueve grupos: **Momentum** (Momentum residual), **ETFs**, **Acciones por score**, **Análisis fundamental** (Evaluador de empresas), **Visor**, **Sectores**, **Panel SP500**, **Desviación estándar** y **Grafo**.

- **Momentum residual**: las carteras de hoy, de 10 y de 20 acciones, una tabla debajo de la otra: las mejores del S&P 500 por retorno 12-2 sobre residuos de mercado, tamaño y valor, ponderadas por el inverso de la volatilidad y con tope por acción y por sector. Muestra los cambios contra la cartera anterior, el peso por sector y el seguimiento, y cada tabla se descarga en CSV.
- **ETFs por gestora**: los ETFs de iShares, Vanguard, SPDR, Invesco y Schwab, con momentum y calidad (costo y tamaño).
- **Modelo por score (EEUU)**: score de momentum, de salud financiera y técnico para cada acción del S&P 500, y Markowitz sobre las mejores.
- **Evaluador de empresas**: análisis fundamental propio de cada acción del S&P 500 (rentabilidad, crecimiento, caja, deuda, valoración, tendencia y comparación con competidores), con un veredicto por categoría. Es independiente de los scores.
- **Visor**: rendimientos de 1 a 12 meses y de 1 a 5 años, Sharpe, beta, caída máxima y comparación contra SPY de las acciones de EE. UU. con capitalización mayor a 100 B y de los 300 ETFs de mayor AUM, con búsqueda, filtros y orden por columna, fila marcada con un clic y descarga en CSV.
  Incluye la tabla **Más de 50 años**: acciones de EE. UU. de empresas fundadas hace más de 50 años, con ticker, sector, año de fundación, el rendimiento de cada uno de los últimos 5 años calendario y el anualizado y acumulado a 5 años.
- **Sectores**: los 11 ETF sectoriales SPDR. Muestra la señal de rotación mensual (los 4 con mejor retorno de los últimos 12 meses cerrados, contra la posición del cierre anterior: MANTENER o ROTAR, y la fecha de la próxima revisión) y el seguimiento de tendencia: retorno a 5 y 20 días frente a hace 5 y 20 días, y retorno de la última semana o desde una fecha elegida, siempre contra el SPY. Lo calcula `topwx sector` (paso opcional del pipeline).
- **Panel SP500**: calidad, valor, riesgo y carteras de gestores de las empresas del S&P 500, con precios de Yahoo Finance y estados financieros de la SEC (10-K y 10-Q). Tiene cinco pestañas: **Resumen**; **Screening** (cada métrica de calidad y de valor como percentil dentro de su sector, con un puntaje y alertas de valores extremos); **Riesgo y retorno** (CAGR, volatilidad, Sharpe, caída máxima, beta, correlaciones entre sectores y extremos de Sharpe); **Empresas** (búsqueda, filtro por sector y descarga de los datos) con una **ficha** por empresa (valoración y calidad frente a la mediana de su sector, precio, fundamentales trimestrales, comparables y gestores que la tienen); y **Carteras 13F** de 12 gestores conocidos (consenso, compras y ventas del trimestre, y una página por gestor). Lo calcula `topwx panel` (paso opcional del pipeline) y requiere el contacto que exige la SEC (`[panel.sec] user_agent` en `backend/config.local.toml` o la variable `SEC_USER_AGENT`). Es la migración del proyecto «Panel de datos del S&P 500» (Rust, Python y Astro) a un backend en Rust y una app en Lit.
- **Desviación estándar**: canal de regresión lineal del precio con bandas a ±1, ±2, ±3 y ±4 desviaciones estándar (como el indicador de TradingView), en ventanas de 10, 5, 3 y 1 año, para el S&P 500, los ETF de «ETFs por gestora» y el IPSA de Chile. Muestra el resumen, las señales (precio en -3σ o -4σ), el gráfico de cada canal y el ranking completo con filtros y orden por columna. Lo calcula `topwx desviacion` (paso opcional del pipeline).
- **Grafo**: relaciones entre unas 90 empresas tecnológicas de EE. UU. (quién suministra a quién, quién invierte en quién y quién compite con quién), con vistas de grafo y burbujas, filtros por tipo, fuente, confianza y sector, marca de cuellos de botella y la frase del documento de la SEC que respalda cada enlace. Los datos los actualiza solo cada lunes el workflow `grafo.yml` (descarga de la SEC, validación de calidad y nueva publicación); a mano: `cargo run --release -- grafo` (en `backend/`), que requiere el mismo contacto de la SEC.
- **About**: tarjetas que explican los conceptos (momentum, Sharpe, Markowitz, mínima varianza, scores...), las fuentes y los límites.

## Requisitos

- [Rust](https://www.rust-lang.org/tools/install) 1.88 o superior
- Opcional: [Node.js](https://nodejs.org/) 22 o superior, solo para las pruebas de lógica del frontend (`cd frontend && node --test`)
- Conexión a internet

## Cómo ejecutarlo

```
git clone https://github.com/loc1263/sp500-momentum.git
cd sp500-momentum/backend
```

**1. Generar los datos** (la primera vez tarda varios minutos; luego solo actualiza lo que falta)

```
cargo run --release -- pipeline
```

El pipeline termina dejando en `frontend/` (app Lit con esbuild, en la raíz del repositorio) los datos de cada página. Con `--skip-site` no los genera.
`cargo run --release -- site` los regenera a partir de los JSON de `backend/output/`, sin volver a descargar nada.

**2. Abrir la web**

```
cargo run --release -- web --servir    # arma frontend/dist y lo sirve en http://localhost:4173
```

No hay que instalar nada para el frontend: la primera vez se descarga solo el ejecutable de esbuild. Sin `--servir`, solo arma el sitio estático en
`frontend/dist`. Para actualizar los resultados, repita los dos pasos.

## Problemas frecuentes

| Síntoma | Solución |
|---|---|
| Una página dice «No se pudo cargar el JSON...» o «Sin momentum residual» | Falta el paso 1: ejecute `cargo run --release -- pipeline` en `backend/` y vuelva a armar el sitio (`cargo run --release -- web`) |
| El navegador no abre `localhost` o el puerto está ocupado | Use `http://127.0.0.1:4173` o elija otro puerto con `cargo run --release -- web --servir --puerto 3000` |
| Errores `TOP-NET-...` durante la descarga | Suelen ser límites de Yahoo Finance o de red; reintente más tarde |

## Más información

- [`TECHNICAL.md`](TECHNICAL.md): cómo funciona, comandos y opciones, modelo por score, configuración, base de datos,
  códigos de error, estructura y tests.
- [`backend/README.md`](backend/README.md): paquetes del backend y rendimiento.

Los datos vienen de Yahoo Finance (vía [`rohoo`](https://github.com/loc1263/rohoo)), de
[`hanshof/sp500_constituents`](https://github.com/hanshof/sp500_constituents) y de Wikipedia. Proyecto de uso personal
y educativo.

## Licencia

[MIT](LICENSE)
