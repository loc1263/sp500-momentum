# Documentación técnica

Detalle de funcionamiento, comandos, configuración, base de datos y códigos de error de
`sp500-momentum`. Para instalar y ejecutar el proyecto, ver el [README](README.md); para los paquetes del
backend y el rendimiento, [`backend/README.md`](backend/README.md).

## Cómo funciona

1. **Composición del índice (Point-in-Time).** Se descarga el CSV histórico del repositorio
   [`hanshof/sp500_constituents`](https://github.com/hanshof/sp500_constituents), que llega hasta cierta
   fecha. Lo posterior se completa con las altas y bajas de la tabla de cambios de Wikipedia
   ([Historical components of the S&P 500](https://en.wikipedia.org/wiki/Historical_components_of_the_S%26P_500)).
   La lista actual de Wikipedia se usa para verificar y para fechas posteriores al último cambio.
2. **Alias de tickers.** Las tablas usan símbolos distintos tras un renombre (por ejemplo `BK` y `BNY`);
   `[tickers.aliases]` los unifica con el símbolo vigente en Yahoo.
3. **Precios.** Se bajan con `rohoo` (precios ajustados, un ticker por request) para todos los tickers que estuvieron en el índice
   durante el histórico, en lotes de 100. Si Yahoo rechaza tickers por rate limit, se reintentan hasta 3 veces
   esperando 10, 20 y 40 s (`TOP-NET-006`); si siguen rechazados quedan sin datos y se informa como error
   (`TOP-NET-005`). Los tickers dados de baja (esperables) solo quedan en el log a nivel DEBUG y se anotan en
   `no_data_tickers`: no se vuelven a pedir hasta pasados `[data] no_data_ttl_days` días (30), ni siquiera con
   `--no-cache`.
4. **Momentum residual.** Se bajan 5 años de precios diarios de las acciones del índice actual (lista y sector GICS del CSV del
   Panel) y de los ETF que arman los factores: mercado = SPY menos la tasa libre (letras a 13 semanas, `^IRX`), tamaño =
   IWM menos SPY y valor = IWD menos IWF. Con los cierres de mes, cada acción se regresa (OLS con intercepto) contra los
   tres factores en los 36 meses que terminan en el último mes de la formación; la señal es el retorno acumulado de los
   residuos, sin el alfa, de los meses t-12 a t-2. Se ordena por la señal en unidades de riesgo residual (residuo acumulado ÷ desviación de los residuos, `risk_adjusted`) y cada cartera de `[[momentum.portfolios]]` (10 y 20 acciones, en ese orden en la página) toma las `top_n` mejores, con un cupo de `floor(n · max_sector_weight)` acciones por
   sector (si un sector se llena, entran las siguientes de otros), con peso
   proporcional al inverso de la volatilidad de 60 ruedas y tope por acción y por sector; lo que supera un tope se reparte
   y, si no se puede invertir todo, queda en caja. La señal se calcula al cierre del último mes cerrado y se opera al cierre
   del día hábil siguiente. Calcula la cartera de hoy, no simula el pasado; el detalle formal está en
   [`docs/modelo-momentum-residual.md`](docs/modelo-momentum-residual.md).
5. **Caché.** Todo se guarda en SQLite. Si se vuelve a correr el mismo día se reutiliza lo descargado;
   `--no-cache` fuerza una descarga nueva, pero no repite dentro de la misma corrida lo que ya bajó (p. ej. las
   acciones en circulación), y `topwx pipeline` lo pasa a los pasos que bajan precios (`quant`). Si es otro día, los
   precios se actualizan de forma incremental: solo se baja lo que falta desde la última descarga (tickers
   nuevos completos; un ticker que pagó dividendo o hizo split desde entonces se vuelve a bajar entero, porque su
   precio ajustado cambió). Una descarga completa solo ocurre con `--no-cache`, sin datos guardados o si se pide
   más histórico que el guardado (`history_years` mayor).

### Universo

Compiten las acciones del S&P 500 actual (la lista del CSV del Panel, con su sector GICS). Como el momentum calcula solo la
cartera de hoy, no hay sesgo de supervivencia que corregir; los sectores son los actuales de cada empresa.

### Limitaciones

- **Factores aproximados.** Mercado, tamaño y valor se arman con ETF (SPY, IWM, IWD, IWF) y la tasa libre con las letras a 13
  semanas (`^IRX`); no son los factores oficiales de Fama y French, pero no tienen rezago de publicación.
- **Sector actual.** El tope por sector usa el sector GICS de hoy de cada empresa.
- **Sin costos.** No incluye comisiones, impuestos ni deslizamiento (slippage).
- **Dependencias externas.** Los datos vienen de Yahoo Finance y de un CSV de GitHub. Si cambia el formato de alguna fuente, el
  comando avisa en el log y no reemplaza el resultado anterior.

## Uso

Los comandos del backend se corren desde `backend/` (las rutas del config son relativas a esa carpeta). Abajo `topwx` es
`cargo run --release --` o el binario que deja `cargo build --release` (`target/release/topwx`).

### Generar y abrir el sitio

El sitio tiene dos partes: el backend deja los datos de cada página y una SPA de Lit 3 compilada con esbuild (`frontend/`) los baja y los pinta en el navegador.

```
topwx pipeline                          # datos + JSON + datos del sitio en ../frontend (public/data y public)
topwx site                              # regenera esos datos desde los JSON de output/ (sin descargar nada)
topwx site --out ../frontend --report output/report.json --visor output/visor.json --evaluator output/evaluator.json
topwx web                               # arma la SPA estática en frontend/dist
topwx web --servir                      # además la sirve en http://localhost:4173 (--puerto para otro)
topwx web --probar                      # solo corre las pruebas del frontend, en Chrome sin ventana
```

`topwx site` (módulo `src/site`) lee `output/report.json` (ETFs, modelo por score y About), `output/momentum.json` (momentum residual), `output/evaluator.json`
(Evaluador) y `output/visor.json` (Visor), que dejan `topwx pipeline`, `topwx export`, `topwx evaluator` y `topwx visor`, y escribe en la app
un JSON por página en `frontend/public/data/` (tablas ya formateadas, gráficos SVG y números es-AR) y, en `frontend/public/`, `empresas/<TICKER>.json`
y `evaluador.xlsx`. Si falta un JSON, esa página dice qué comando correr y el resto se genera igual. Primero hay que haber corrido
el pipeline al menos una vez. Esos datos no se versionan. La SPA (`frontend/src/views`, `components`) baja el JSON de su página y la pinta; `topwx web` copia `index.html` a un `.html` por
ruta y a `404.html` para que abrir o recargar una dirección responda 200, sin servidor, y `frontend/dist` se puede publicar en cualquier hosting estático. En una subruta (GitHub Pages) se arma con
`topwx web --base <repositorio>` (por defecto, la variable `SITE_BASE`).

`topwx web` (módulo `src/web`) compila `frontend/src` con esbuild, copia `public/`, inyecta la CSP y deja el resultado en `frontend/dist`; `--dir` cambia la carpeta de la app
(`../frontend`). esbuild es un ejecutable suelto de versión fija: la primera vez se descarga a `frontend/.esbuild/` y se verifica su SHA-512; la variable `ESBUILD`
permite usar otro. No hace falta instalar nada para el frontend: Lit e Inter están en `frontend/vendor/` (ver [`frontend/vendor/README.md`](frontend/vendor/README.md)).

Para no generar cientos de archivos, el evaluador no tiene una página por empresa: es una página y
El backend deja los datos ya formateados en archivos JSON chicos (`empresas/<TICKER>.json`) que el navegador pide solo cuando los necesita y que la vista `EmpresaView` pinta en el navegador. La
empresa se elige con el hash de la dirección (`empresa.html#AAPL`). Los scripts
son módulos, así que el sitio no abre con `file://`: use `topwx web --servir` o un servidor estático. Sin JavaScript, ninguna página muestra contenido.

### Pipeline completo

```
cd backend
topwx pipeline                           # todo: actualiza datos, momentum residual, JSON y datos del sitio (luego topwx web)
topwx pipeline --tests          # corre antes los tests
topwx pipeline --no-cache       # vuelve a bajar los precios del modelo por score
topwx pipeline --jobs N         # pasos a la vez (4 por defecto; 1 = uno tras otro)
topwx pipeline --skip-momentum  # omite el momentum residual
topwx pipeline --skip-etfq      # omite los ETFs por gestora
topwx pipeline --skip-quant     # omite el modelo por score
topwx pipeline --skip-evaluator # omite el evaluador de empresas
topwx pipeline --skip-visor     # omite el visor de acciones grandes y ETFs
topwx pipeline --skip-desviacion # omite el canal de desviación estándar
topwx pipeline --skip-sector     # omite la página Sectores
topwx pipeline --skip-panel      # omite el Panel SP500
topwx pipeline --skip-site      # no genera el sitio estático al final
```

Cada paso corre en su propio proceso y, si uno obligatorio falla, no se lanzan más (los que ya corren terminan). Al final imprime el tiempo de cada paso.

Los pasos independientes corren a la vez (`--jobs`, 4 por defecto), cada uno con su propio ritmo hacia Yahoo (≈25 solicitudes por segundo); con 4 a la vez no hubo límites de Yahoo ni con `--no-cache`. Su salida se imprime entera al terminar cada paso. Dependencias: `desviacion` espera a `etfq` (lee su resultado), `evaluator` espera a `quant` (lee su OHLCV) y `export`, `site` y `prune` esperan a todos los demás. El historial y el JSON los escribe solo el paso `export`, para que los pasos paralelos no se pisen.
El evaluador de empresas es obligatorio porque su página es la portada del sitio. Las excepciones son el visor, el canal de desviación estándar, el Panel SP500 y los sectores, que son pasos **opcionales**: si falla (por ejemplo por un límite de Yahoo) se avisa y el pipeline sigue, así el resto se exporta y se publica igual; el resumen lo marca como «FALLÓ (opcional, se siguió)» y el código de salida no cambia.

### Scripts sueltos

```
topwx momentum                       # cartera de momentum residual de hoy (parámetros en [momentum] del config)
topwx etfq                           # ETFs de iShares, Vanguard, SPDR, Invesco y Schwab: momentum y calidad
topwx prune                            # borra la caché vencida y los precios fuera de la ventana
cargo test                                    # tests del backend
```

### Momentum residual (`topwx momentum`)

Calcula las carteras de hoy: las mejores acciones del S&P 500 por momentum residual, ponderadas por el inverso de la volatilidad.
Los parámetros están en `[momentum]` del `config.toml` (ventanas y volatilidad) y una cartera por `[[momentum.portfolios]]` (`top_n` y topes). Los precios salen de la
caché de precios en disco (`[price_cache]`), que comparten el visor, el canal de desviación y los sectores: solo se baja lo que falta.

Deja `output/momentum.json` y guarda cada cartera en la tabla `momentum_picks` (el historial se respalda en `history/history.json`).
Además de las posiciones, informa:

- **Cambios vs. la cartera anterior:** qué tickers entran, salen y se mantienen respecto de la última cartera guardada.
- **Peso por sector** y la **caja**, si los topes no permiten invertir todo.
- **Seguimiento (solo en la web):** para cada cartera guardada, el retorno ponderado desde el cierre siguiente a su señal hasta
  la señal siguiente (o hasta hoy), comparado con el SPY. Hace falta acumular carteras (una por mes) antes de que diga algo.

Correr el comando dos veces el mismo mes reemplaza la cartera de ese mes en lugar de duplicarla. La señal siempre es del último
mes cerrado: el mes en curso no entra.

**Carteras de seguimiento (`[momentum.tracking]`, `src/momentum/diaria.rs`).** Siguen en el tiempo la cartera de 10 acciones y se
guardan en `history/seguimiento.json`, que se versiona en git. Cada vez que la cartera de hoy es otra que con la que partió la última
cartera seguida (se comparan los tickers, sin importar el orden) nace una **cartera seguida** nueva, armada ese día a pesos iguales (una
ranura de 1/10 por acción). Las anteriores no se cierran: siguen vivas y se miden por separado. Correr el pipeline otra vez el mismo
día no duplica nada. Cada cartera seguida aplica estas reglas:

- **Stop de pérdida (`stop_loss`, 20 %), a diario:** sale toda acción cuyo rendimiento desde su entrada llegó a -20 %. No vuelve a entrar
  hasta la siguiente revisión, aunque siga en la cartera del día.
- **Revisión (`review_days`, 30 días desde el inicio de esa cartera, y así cada 30):** salen las acciones que cotizan bajo su media móvil
  de `sma_days` ruedas **y** tienen rendimiento negativo desde su entrada. Si solo se cumple una de las dos condiciones, se quedan.
- **Reemplazos:** cada vacante se llena con una acción de la cartera de ese día que no se tenga (ni haya salido hoy, ni esté bloqueada
  por el stop), en el orden del ranking. El valor de la ranura pasa a la acción que entra. Si no hay candidatas, la ranura queda en
  caja y se llena el primer día que aparezca una.
- **Medición:** valor de cada cartera contra el SPY, ambos en base 100 el día de inicio de esa cartera, con precios ajustados
  (dividendos) y sin costos. El rendimiento de cada posición se recalcula con los precios ajustados de hoy; el precio de entrada que se
  muestra es el de ese día.
- El día de inicio es el último con datos del SPY, no la fecha del reloj: un fin de semana usa el viernes.

La página de momentum muestra una tabla con todas las carteras seguidas (inicio, días, con qué acciones partió, abiertas y cerradas,
rendimiento contra el SPY y próxima revisión) y, bajo ella, el detalle de la que se elija: con qué partió, qué tiene hoy, la curva
contra el SPY y sus posiciones abiertas y cerradas.

### Evaluador de empresas (`topwx evaluator`)

Análisis fundamental de cada acción del **S&P 500 actual** (~500 empresas), una foto de hoy. Es una
sección aparte: **no usa ni modifica** los scores ni el ranking de los otros modelos. Los datos salen de Yahoo Finance vía `rohoo`
(`quoteSummary`, `fundamentals-timeseries` y el historial diario de 1 año). `quoteSummary` y las series se guardan en SQLite (tabla `fundamentals`, `src/company.rs`),
compartida con el modelo por score y reutilizada durante `[quant] fundamentals_ttl_days` = 7 días. El historial de precios sale del OHLCV que dejó `quant` ese día y solo se baja
si falta; el del S&P 500 se pide en cada corrida.

```
topwx evaluator             # ~1 minuto sin caché
```

El resultado es `[evaluator] output` (`output/evaluator.json`, ignorado por git como `report.json`), que la página
carga solo al abrirse. Trae un diccionario de métricas (nombre, unidad y explicación, una sola vez) y, por empresa, las categorías con
sus métricas, nivel (`good`, `warn`, `bad`, `info`, `na`) y veredicto. Los umbrales están en `src/evaluator/analyze.rs`.

| Categoría | Métricas |
|---|---|
| Rentabilidad | margen neto, margen operativo del último trimestre, ROE, ROIC, margen bruto (informativo) |
| Crecimiento | crecimiento de ingresos y del EPS, calidad de la utilidad (Forward P/E ÷ P/E) |
| Caja | flujo de caja libre, su margen, cobertura del capex, rendimiento sobre la capitalización y payout (solo si paga dividendo) |
| Deuda y liquidez | deuda neta, deuda neta/EBITDA, años de flujo operativo para pagarla, cobertura de intereses, liquidez corriente, deuda/patrimonio |
| Valoración | P/E, Forward P/E, EV/EBITDA, EV/FCF, PEG, P/S y P/B (informativos), tendencia del precio (precio frente a la SMA 200, rendimiento de 3 y 6 meses, distancia al máximo de 52 semanas), potencial al precio objetivo, posición en el rango de 52 semanas, beta, dividendo, consenso (las tres últimas son informativas) |
| Tendencia | ingresos, utilidad, EPS, flujo libre, margen operativo, margen bruto y deuda de hasta 5 años fiscales (CAGR o variación; Yahoo suele traer 4) |
| Vs. competidores | las métricas clave frente a la mediana de hasta `[evaluator] peers` = 3 empresas de la misma industria (si no hay, del mismo sector) y mercado, con la capitalización más cercana |

- **Fuente de los datos de caja y resultado**: las series de 12 meses (`trailing*`) mandan sobre `quoteSummary`, porque `freeCashflow` y `ebitda` de
  `quoteSummary` no cuadran con los estados financieros (en MSFT el FCF de `quoteSummary` era 3 mil millones contra 60 reales). Con esas series se
  calculan el EV (capitalización + deuda − caja; sin dato si las monedas difieren), EV/EBITDA, EV/FCF, deuda neta/EBITDA y ROIC
  (EBIT × (1 − tasa) ÷ capital invertido).
- **Series que Yahoo dejó de entregar** (`src/company.rs`): faltan los ingresos totales, el EBITDA de 12 meses y el EPS. Cada serie vacía se completa entera desde una sola
  fuente. Ingresos (anuales y trimestrales): utilidad bruta + costo de ventas si cubren las mismas fechas que los ingresos operacionales, y si no, estos últimos (que en algunas
  empresas difieren de los totales). EBITDA: el de `quoteSummary`; el normalizado solo si falta. Depreciación y amortización: la depreciación conciliada. El EPS anual no
  tiene sustituto y la Tendencia lo muestra como «Sin datos». Una respuesta sin ingresos anuales no se guarda en el caché.
- **Diagramas de flujos** (ficha de la empresa, `src/evaluator/statements.rs` y `src/site/flows.rs`): dos diagramas Sankey por ejercicio anual
  (Yahoo trae hasta 4): *ingresos* (ingresos → costo de ventas y utilidad bruta → gastos operativos (SG&A, I+D) y utilidad operativa → antes de impuestos → impuestos y utilidad neta)
  y *caja* (utilidad neta, pago en acciones, depreciación y capital de trabajo → flujo operativo → CapEx y flujo libre → recompras, dividendos, pago de deuda y caja retenida).
  Los datos son series anuales que se suman a la descarga compartida de `src/company.rs` (`TYPES`; subir `VERSION` obliga a bajar de nuevo el caché). Las partidas que no se
  informan se derivan de las demás para que los flujos cuadren (impuestos = antes de impuestos − utilidad neta; capital de trabajo = flujo operativo − utilidad neta − pago en acciones − depreciación).
  Si el ejercicio tuvo pérdida, flujo libre negativo o la empresa no informa costo de ventas (bancos y aseguradoras), el diagrama no se dibuja y la ficha dice por qué. El SVG sale
  del backend y se inserta tal cual; en pantallas angostas se desplaza de lado. No hay desglose de ingresos por línea de negocio: Yahoo no lo entrega.
- **Umbrales de valoración**: EV/EBITDA barato bajo 10 y caro sobre 18; EV/FCF bajo 15 y sobre 30; PEG bajo 1 y sobre 2 (como el P/E: bajo 15 y sobre 30).
  Un resultado negativo es «Sin utilidad», «Sin caja libre» o «Sin crecimiento». Deuda neta/EBITDA: bajo 2× bien, sobre 3× alerta. ROIC: 15 % o más bien, bajo 10 % alerta.
  Payout: bajo 60 % bien, sobre 80 % alerta.
- **Sólida y barata** (columna y filtros del listado, `src/evaluator/screen.rs`): *sólida* = Rentabilidad y Caja en «Bien» y solvencia en «Bien» (deuda neta/EBITDA hasta 2× o caja neta y, si hay dato, cobertura de intereses de 8× o más; no usa el veredicto de Deuda y liquidez porque deuda/patrimonio y la liquidez corriente se distorsionan en empresas que recompran acciones o en redes de pago);
  *barata* = al menos dos de P/E, EV/EBITDA y EV/FCF con dato y ninguno en «Caro». No usa el veredicto de Valoración, que también promedia beta y
  potencial al precio objetivo. Se calcula en el sitio a partir de los niveles ya guardados, así que no cambia el JSON. Los bancos no califican como
  sólidos (sin EBITDA). Es un filtro para revisar, no una recomendación.
- **Exportar Excel** (botón del listado, `evaluador.xlsx`): todas las empresas y todas las métricas, sin aplicar los filtros de la página. Cada valor lleva el color
  de su nivel (verde, amarillo, rojo; las informativas y sin dato quedan sin color) y los números van como números con su formato, para ordenarlos y filtrarlos.
  Lo arma `src/site/evaluator.rs` con `src/xlsx.rs` al generar el sitio, así que se actualiza solo con `topwx site` o el pipeline.
- **Tendencia del precio** (`src/evaluator/momentum.rs`, en Valoración; sale del historial diario de 1 año): precio sobre su SMA 200 es «Bien» y bajo ella «Alerta».
  Rendimiento de 3 y 6 meses: «Bien» si es positivo y no queda bajo el S&P 500 en el mismo plazo; «Atención» si cumple solo una de las dos cosas (sube menos que el
  índice, o cae menos que él); «Alerta» si cae y además rinde menos que el índice. Distancia al máximo de 52 semanas: hasta 10 % «Bien», hasta 15 % «Atención», más «Alerta».
  Estas métricas también cuentan en el veredicto de Valoración, y miden el precio y no si la empresa es barata: la columna «Sólida y barata» no las usa.
  Sin historial del S&P 500, el rendimiento solo se compara con cero.
- **ROE**: sobre 60 % queda en «Atención» con la etiqueta «Muy alto», porque suele ser un patrimonio muy pequeño (recompras o pérdidas) y no eficiencia.
- **Veredicto**: «Bien» si el promedio de los niveles es alto (≥ 1,5 sobre 2) y ninguno es alerta, «Alerta» si es bajo (< 0,9). El
  general aplica la misma regla a los veredictos de las categorías. Las métricas informativas y sin datos no cuentan.
- **Bancos y aseguradoras** (sector `Financial Services` sin liquidez corriente): su deuda y su caja son materia prima del negocio,
  así que caja, deuda y liquidez no se evalúan. Visa y Mastercard, que sí informan liquidez, se miden con todo.
- **Monedas**: el precio y la capitalización van en la moneda de cotización (USD u otra); los montos de los estados financieros, en la
  suya (`fin_currency`, algunas empresas extranjeras informan en otra). Si difieren no se calcula el rendimiento de caja libre.
- **Cobertura mínima**: si menos de `[evaluator] min_coverage` (50%) de las empresas tienen datos, no se guarda el resultado y se
  conserva el JSON anterior (`TOP-EVA-002`). Las empresas sin datos se avisan con `TOP-EVA-001`.

### Visor (`topwx visor`)

Tabla de **rendimientos, riesgo y comparación contra SPY** de las acciones de EE. UU. con capitalización mayor a 100 B (mega cap desde
200 B) y de los 300 ETFs de mayor AUM (más los de `[visor] tickers`), una foto de hoy. Es una sección aparte: arma su
propio universo con el screener de Yahoo (`rohoo`) y no usa la base SQLite ni los otros modelos. Cada corrida baja de nuevo el
historial de 6 años (con dividendos) de cada instrumento y reemplaza el JSON (~450 instrumentos, ~50 segundos).

```
topwx visor
```

El resultado es `[visor] output` (`output/visor.json`, ignorado por git), con una tabla por tipo (`acciones`, `etf` y `veteranas`):
columnas, filas (`null` = sin dato) y cómo se formatea y se colorea cada columna; el sitio solo la dibuja.

| Columna | Cálculo |
|---|---|
| `ret_1m` … `ret_12m`, `ret_1y`, `ret_2y`, `ret_3y`, `ret_5y` | retorno acumulado %, con cierres ajustados; un mes = 21 ruedas y un año = 252 |
| `sharpe` | (CAGR a 3 años − `[visor] rf`) ÷ volatilidad anual a 3 años. No es el Sharpe clásico sobre retornos en exceso |
| `beta` | covarianza con SPY ÷ varianza de SPY, retornos diarios de 3 años (mínimo 252 fechas en común) |
| `max_drawdown`, `dist_max52`, `vs_ma200` | mayor caída a 5 años; distancia al máximo de 252 ruedas; precio contra la media de 200 ruedas |
| `rel_spy_1y`, `rel_spy_3y`, `ytd_vs_spy`, `vs_spy` | rendimiento menos el de SPY; `SUPERA` si el YTD supera al de SPY |
| `dividend_yield` | dividendos de los últimos 365 días ÷ último cierre |
| `verdes` | cantidad de celdas verdes de la fila (mismas reglas que el color de la tabla, definidas en `src/visor/table.rs`) |

- **Más de 50 años** (`veteranas`): acciones de EE. UU. con capitalización mayor a `[visor] veteran_cap_min_billions` (5 B) de empresas
  fundadas hace al menos `[visor] veteran_years` (50) años. Yahoo no tiene un campo de fundación: el año sale del resumen del negocio
  (`longBusinessSummary`) buscando «founded / established in AAAA» y, si no hay, «incorporated / organized / formed in AAAA»
  (`visor.FoundedYear`); si el resumen no lo dice, la empresa no aparece. «Incorporated» es la constitución legal y a veces no
  coincide con la fundación. Como pedir el `Info` de miles de acciones topa con el límite de Yahoo y el año no cambia, se guarda en
  `[visor] veteran_cache` (`data/founded.json`, que el workflow restaura entre corridas) y cada corrida solo consulta las que faltan;
  las que Yahoo no contesta se reintentan en la siguiente (la primera corrida es lenta). Columnas: `ticker`, `nombre`, `sector`,
  `fundada` (año), `anio_AAAA` (rendimiento % de cada uno de los últimos 5 años calendario completos: cierre de diciembre contra el de
  diciembre anterior, sin el año en curso), `ytd` (rendimiento del año en curso), `anualizado_5a` y `acumulado_5a` (esos cinco rendimientos compuestos y su media
  geométrica anual; `null` si falta alguno) y `market_cap_B`. No tiene `verdes` ni comparación contra SPY.
- **Color**: los rendimientos, `vs_ma200` y los relativos son verdes si son > 0 y rojos si son < 0. Verde también: Sharpe > 1, caída
  máxima ≥ −25%, distancia al máximo ≥ −10%, dividendo ≥ 2% y TER ≤ 0,20% (solo ETFs).
- **Apalancados**: se descartan los ETFs apalancados e inversos del universo (por nombre y categoría, `visor.IsLeveraged`), salvo los de
  `[visor] tickers` o con `include_leveraged = true`. Las acciones preferentes (ticker `-P…`, como WFC-PC) quedan fuera
  de «Acciones» y de «Más de 50 años».
- **Caché de historial**: usa la caché de precios compartida de `[price_cache]`, que pide a Yahoo solo los días nuevos.
- **Cobertura mínima**: si menos de `[visor] min_coverage` (50%) de los instrumentos de un tipo tienen datos, no se guarda nada y se
  conserva el JSON anterior (`TOP-VIS-004`). Los que no tienen historial se avisan con `TOP-VIS-003`.

### Desviación estándar (`topwx desviacion`)

Canal de regresión lineal del cierre ajustado con bandas a ±1, ±2, ±3 y ±4σ (σ de los residuos, ddof = 1, escala lineal, como el indicador de
TradingView). Para cada instrumento calcula los canales de 10, 5, 3 y 1 año (2500, 1250, 750 y 250 sesiones, cada uno con su propia regresión), el z de hoy
(`(precio − recta) / σ`), el z en escala logarítmica (`z_log`), el precio de las bandas -3σ y -4σ y el % que falta para tocarlas. Es una sección
aparte: arma su propio universo y baja `[desviacion] years` (11) años de precios en cada corrida, sin usar SQLite.

```
topwx desviacion
```

- **Universos** (`src/desviacion/universo.rs`): S&P 500 (tabla vigente de Wikipedia: símbolo, nombre y sector GICS; capitalización con
  `Quotes`), ETF (los de «ETFs por gestora», sin bonos, preferentes ni divisas; se leen del último reporte de `topwx etfq` en SQLite, con su categoría, así que el paso debe
  correr después de etfq; sin ese reporte el universo falla con `TOP-DES-001`) e IPSA (`ipsa_lista.csv`, tickers `.SN`, precios en CLP).
  La lista del IPSA se edita a mano y va incluida en el binario (`include_str!`); cambia cada enero. El ranking va por `z` y, en ETF, por `z_log`.
- **Salida** (`[desviacion] output_dir`, `output/desviacion/`, ignorada por git): por universo, `<id>/index.json` (tabla) y
  `<id>/series/<TICKER>.json` (precios semanales y coeficientes de cada regresión). `topwx site` los copia a `frontend/public/desviacion/` y
  `desviacion.js` baja la tabla al abrir la página y la serie al elegir un instrumento.
- **Pendiente** (`slope_yr_pct` y las de 5, 3 y 1 año): tasa anual compuesta de la regresión de ln(precio) de la misma ventana,
  `exp(b·252) − 1`; `bajista` es pendiente a 10 años negativa. El canal dibujado y `z` siguen siendo lineales, así que sus inclinaciones pueden
  no coincidir.
- **Omitidos**: los instrumentos con menos de 500 sesiones no entran; los de menos de 2500 usan lo disponible (`historia_corta`).
- **Cobertura mínima**: si menos de `[desviacion] min_coverage` (50%) de un universo tiene precios, ese universo no se guarda y se conserva el
  anterior (`TOP-DES-003`); un universo que falla no detiene a los demás (`TOP-DES-001`) y solo es error que ninguno quede listo (`TOP-DES-004`).

### Sectores (`topwx sector`)

Señal de rotación mensual y seguimiento de tendencia de los 11 ETF sectoriales SPDR (XLB, XLC, XLE, XLF, XLI, XLK, XLP, XLRE, XLU, XLV, XLY),
con SPY de benchmark. Es una sección aparte: baja `[sector] years` (5) años de precios diarios en cada corrida, sin usar SQLite. Los tickers y
nombres están en `src/sector.rs`.

```
topwx sector
```

- **Señal** (`src/sector.rs`): del precio diario se toma el último de cada mes cerrado (el mes en curso se descarta) y se rankean los
  ETF por retorno de `[sector] lookback` (12) meses. La posición nueva son los `[sector] top` (4) mejores, con igual peso, al último cierre; la
  posición actual es la del cierre anterior. Si difieren, la señal es ROTAR. No hace falta simular el histórico porque la selección no depende
  de costos ni de capital. XLRE (desde 2015) y XLC (desde 2018) entran al ranking al cumplir los meses de la ventana. La próxima revisión es el
  primer día del mes siguiente, cuando el mes en curso ya está cerrado.
- **Tendencia** (`src/sector.rs`): retorno a 5 y 20 días hábiles, el mismo medido hace 5 y 20 días, si el precio está sobre su
  media de 50 días y si el retorno de 20 días sube, baja o se mantiene (umbral de 0,2 puntos) frente a hace 5 días. Los sectores con menos de 55
  sesiones quedan en `omitidos`.
- **Salida** (`[sector] output`, `output/sector.json`, ignorada por git): tendencia, series de precios alineadas a un calendario común, SPY y
  señal. `topwx site` lo pasa como cuerpo de `data/sector.json` y `sector.js` dibuja los gráficos de barras en SVG.
- **Cobertura mínima**: si faltan los precios del SPY o menos de `[sector] min_coverage` (50%) de los sectores tiene datos, no se guarda nada y
  se conserva el JSON anterior (`TOP-SEC-002`). Los ETF sin precios se avisan con `TOP-SEC-001`.

### Panel SP500 (`topwx panel`)

Migración del proyecto «Panel de datos del S&P 500» (que estaba en Rust, Python y Astro) a un backend en Rust y una app en Lit. Descarga los precios de las empresas del
índice (Yahoo, vía `rohoo`) y sus estados financieros (SEC EDGAR), calcula indicadores, screening de calidad y valor, riesgo y retorno, y
trae las carteras de gestores conocidos (formularios 13F). No usa SQLite: cada etapa deja archivos CSV en `[panel] output_dir`
(`output/panel/`, ignorada por git) y el análisis deja los JSON del sitio en `output/panel/web/`.

```
topwx panel                                   # las cinco etapas
topwx panel precios sec                       # solo esas (las etapas y las opciones se pueden mezclar)
topwx panel analisis                          # recalcula el análisis con los archivos que ya hay, sin descargar nada
topwx panel --simbolos AAPL,MSFT,BRK.B        # modo parcial: los archivos llevan el sufijo _parcial y no pisan los completos
```

- **Contacto de la SEC.** La SEC exige identificarse en cada solicitud con «Nombre correo@dominio.com». Se toma de la variable de entorno
  `SEC_USER_AGENT` (en GitHub, el secreto del mismo nombre) o de `[panel.sec] user_agent` en
  `backend/config.local.toml`, que no se versiona; `config.toml` es público y no debe llevarlo. Sin contacto, `topwx panel` falla de entrada
  con `TOP-PAN-001`, antes de descargar nada. El contacto solo se envía a sec.gov.
- **Etapas** (`src/panel/`). `precios` y `sec` corren en paralelo (servidores distintos); `indicadores` necesita a ambas; `carteras` corre
  después de la SEC (el límite de la SEC es por IP: 10 solicitudes por segundo, se usan 8); `analisis` cierra.
  - `precios` (`precios.rs`): `Close` sin ajustar, `AdjClose` (con dividendos) y splits de `[panel.prices] years` (5) años, más las referencias
    `^GSPC` (beta y correlación) y `^IRX` (tasa libre de riesgo del Sharpe). Un símbolo cuyo último precio es anterior al del resto se avisa.
    Archivos: `sp500_precios.csv`, `sp500_splits.csv`, `referencias.csv` y `sp500_empresas.csv` (con sector GICS).
  - `sec` (`sec.rs`, `sec_http.rs`): baja el `companyfacts` XBRL de cada empresa y arma `sec_fundamentales.csv` (una
    fila por empresa y período Q, 6M, 9M o FY, una columna por métrica de `[[panel.fundamentals.metrics]]`; el primer concepto con dato gana,
    salvo en los ingresos) y `sec_acciones.csv` (los hechos de acciones en circulación que usa la valoración). Para cada período se usa el hecho presentado más
    recientemente (`Filed` máximo): las cifras son las últimas reexpresadas, no las originales. Excepción: un año completo del 10-K manda
    sobre uno de un 10-Q posterior.
    - **Ingresos** (`total`): compiten los conceptos de total y dos sumas (interés neto + no financieros en bancos; arriendos + contratos
      en REIT, si los arriendos son lo principal). Cada empresa usa como base el primero, en orden de preferencia, que no sea parcial
      (≥ 75 % del mayor) y cubra ≥ 80 % de los períodos de los últimos dos años del más completo; otro solo completa huecos si difiere de la base 5 % o menos, o
      nunca se solapan, para no mezclar bases entre trimestres y años.
    - **Depuración:** en ingresos, dividendos, recompras y capex, un año menor que sus 9 o 6 meses queda vacío (`cumulative`). Un pago con
      signo negativo se corrige solo si el acumulado menor del mismo año lo respalda; si no, queda vacío (`outflow`).
    - **Cambios de CIK:** `[panel.sec.predecessors]` une la historia del CIK anterior (XOM, SYY).
  - `indicadores` (`indicadores.rs`, `estadistica.rs`): trimestres derivados de los acumulados (Q4 = FY − 9M; el TTM suma el año
    fiscal previo), márgenes, retornos, apalancamiento y crecimiento (`sp500_indicadores.csv`), y la valoración actual (`sp500_valoracion.csv`).
    Un ratio queda vacío si el denominador es nulo o negativo, y los cambios interanuales si la base es ≤ 0. La deuda total suma la deuda de
    largo plazo, la porción corriente (sin contarla dos veces) y los arrendamientos financieros. Las empresas sin un año fiscal completo
    (p. ej. escisiones recientes como HONA o VYLR) no tienen fila en `sp500_valoracion.csv`, pero figuran sin puntaje, con la marca `sin_fundamentales` en `empresas.json`.
  - `carteras` (`carteras.rs`): 13F-HR originales de los gestores de `[[panel.portfolios.managers]]` (últimos `quarters`),
    con las filas de sub-gestores sumadas por título. Algunos gestores informan el valor en miles de dólares: se detecta por el precio mediano
    implícito (`min_median_price`) y se corrige. Archivo: `carteras.csv`.
  - `analisis` (`analisis.rs`): calcula todo y escribe `web/` (ver abajo).
- **Capitalización.** Precio sin ajustar por dividendos × acciones, llevadas a la base actual con los splits posteriores a su informe. La fuente
  de las acciones queda en `SharesCheck`: `ok` (la portada la respalda el balance o el promedio diluido), `sin_verificar`, `inconsistente`
  (sin capitalización), `promedio_diluido` (sin portada, con P/S verosímil entre `ps_min` y `ps_max`) y `sin_acciones`. Algunas empresas con varias
  clases de acciones quedan sin valoración.
- **Screening.** Cada métrica de `[[panel.quality]]` y `[[panel.value]]` se convierte en un percentil (0-100, promedio de empates) dentro del sector
  (o del universo si el sector tiene menos de `min_sector_companies` datos); cada grupo promedia sus métricas, cada eje sus grupos y el puntaje
  es `quality_weight` × calidad + `value_weight` × valor. Las alertas de `[panel.alerts]` marcan valores extremos en la columna «Revisar».
- **Riesgo.** Retornos diarios con `AdjClose` que no cruzan huecos de datos; Sharpe con el promedio de `^IRX` en el período; beta y correlación
  frente a `^GSPC` (o el promedio simple del universo si faltara); con menos de `min_sessions` sesiones no hay métricas anuales.
- **Carteras.** Los emisores de los 13F se emparejan con el S&P 500 por nombre normalizado (sin puntuación, abreviaturas expandidas, sin sufijos, con
  nombres cortados a ~30 caracteres); los casos conocidos se corrigen en `[panel.holdings] alias`. Los cambios (nueva, aumentada, reducida, igual,
  vendida) comparan acciones con el trimestre anterior, ajustadas por los splits. El consenso solo cuenta gestores cuyo último 13F no es más
  antiguo que `max_age_days` respecto del más reciente.
- **Salida del análisis** (`output/panel/web/`): `meta.json` (con `version`: un cambio incompatible exige subirla en `analisis.rs` (`VERSION_CONTRATO`) y en `site`),
  `empresas.json`, `mercado.json`, `fichas/<SIMBOLO>.json`, `carteras.json` y `carteras/<CIK>.json`. Los datos ausentes salen como `null`,
  nunca como NaN. `topwx site` los lee (`src/site/panel.rs`), calcula las medianas por sector, los comparables y los gestores de cada
  empresa y escribe `frontend/public/panel/` (una ficha por empresa y un archivo por gestor, que la vista pide solo cuando los necesita).
- **Cobertura mínima.** Si fallan más de `[panel] max_failed` símbolos en `precios` o `sec`, no se guarda la etapa y se conserva el archivo anterior
  (`TOP-PAN-003`). Todos los archivos se escriben a un archivo parcial que se renombra al terminar: una corrida interrumpida no deja datos truncados.
- **Fiabilidad.** Nada se rellena ni se interpola: un dato que falta deja vacío lo que depende de él, y lo que se omite queda en el log
  (`TOP-PAN-006`). Antes de dar un cambio por bueno se compara con una corrida del proyecto original (mismos CSV de entrada: el JSON de salida
  coincide con tolerancia 1e-9).
- **Límites de los datos.** El universo son las empresas que hoy integran el índice (sesgo de supervivencia). Los fundamentales son los últimos
  reexpresados, no sirven para simular lo que se sabía en cada fecha. Los 13F son una foto trimestral con hasta 45 días de retraso, solo de
  acciones de EE. UU., sin posiciones cortas ni efectivo. `AdjClose` varía en la 6.ª cifra significativa entre descargas por el redondeo de
  Yahoo. Yahoo puede limitar las IP de los runners de GitHub.
- **Diferencias con el proyecto original.** Los archivos intermedios son CSV sin `Open`, `High`, `Low` ni `Volume` (no se usaban), con los splits
  como razón y sin el CSV largo de 593 MB de `companyfacts`: `sec_acciones.csv` guarda solo los hechos de acciones. No se escriben
  `screening.csv` ni `riesgo.csv`. La ficha de una empresa muestra la variación de acciones de cada gestor.

### Modelo por score (`topwx quant`)

Un score para cada acción del S&P 500 actual, es una foto de hoy. Corre dentro del pipeline, deja todo en
SQLite (`quant_runs`, `fundamentals` y `ohlcv`) y en el JSON que lee la web.

```
topwx quant             # ~1-2 minutos (baja datos financieros y OHLCV de ~500 empresas)
topwx quant --no-cache  # vuelve a descargar precios, OHLCV y datos financieros
```

1. **Score de momentum (0-100)**: promedio del ranking de cada acción en el retorno de 12 y de 6 meses, sin contar el último
   mes (momentum 12-1 y 6-1), entre todas las que tienen un año completo de precios.
2. **Score de salud financiera (0-100)**: se bajan de Yahoo Finance los indicadores de los últimos estados financieros de
   cada empresa (se reutilizan `[quant] fundamentals_ttl_days` días) y se rankean en cuatro grupos; cada grupo promedia su
   ranking en los indicadores que tenga y la salud promedia los grupos disponibles:
   - *Rentabilidad*: ROE, ROA, margen operativo y margen neto.
   - *Solvencia*: deuda/patrimonio, deuda neta/EBITDA y caja/deuda (menos deuda es mejor; patrimonio negativo o EBITDA no
     positivo con deuda neta cuentan como lo peor).
   - *Liquidez*: liquidez corriente y prueba ácida.
   - *Generación de caja*: flujo de caja libre (FCF) y flujo operativo sobre ventas, FCF sobre la capitalización, conversión de
     la utilidad en caja (FCF / utilidad neta, entre -100% y 200%; sin utilidad positiva no se mide), flujo operativo sobre la
     deuda y consistencia (parte de los últimos 4 años, de los estados anuales, con FCF positivo; hacen falta al menos 3).
     Una empresa que genera caja de forma sostenida es más confiable, así que este grupo pesa el doble en la salud
     (`[quant] health_weights`, en el orden rentabilidad, solvencia, liquidez y caja).

   Los bancos y aseguradoras (sector *Financial Services* sin liquidez corriente informada) no tienen deuda neta, liquidez ni flujo de caja comparables, así que
   solo se miden con rentabilidad. El selector «Detalle» de la tabla de la web muestra, en lugar de los indicadores, el score (0-100) de
   cada grupo de salud (y los «Grupos medidos», de 4) o de cada grupo técnico.
3. **Score técnico (0-100)**: se bajan de Yahoo los precios de apertura, máximo, mínimo y cierre ajustados y el volumen del
   último año y medio (se guardan en `ohlcv` y se renuevan una vez por día). Cada indicador se traduce a una señal de 0 a 1
   (1 = lo más alcista); las señales se promedian en cuatro grupos y el score es la posición de la acción según el
   promedio de los grupos:
   - *Tendencia*: precio sobre las EMA de 20, 50 y 200, EMA 20 sobre la 50 y la 50 sobre la 200, y dirección y fuerza de la
     tendencia (ADX de 14 con +DI y -DI).
   - *Impulso*: MACD (12, 26, 9: línea sobre la señal, línea sobre cero e histograma creciente), RSI de 14, estocástico lento
     (14, 3) y posición en las bandas de Bollinger (20, 2).
   - *Volumen*: OBV sobre su EMA de 20 y sobre su nivel de hace 20 ruedas, y MFI de 14.
   - *Posición*: cercanía al máximo de 52 semanas y lugar dentro del rango de 52 semanas.

   El RSI, el estocástico y el MFI no premian cualquier valor alto: favorecen la zona alcista (hasta 70, 80 y 70) y penalizan
   levemente la sobrecompra. Se calculan con una implementación propia (RSI y MACD coinciden con una referencia escrita a
   mano en los tests).
4. **Score final**: promedio de los tres (`[quant] weights` permite darles otro peso). La tabla definitiva ordena por él (las
   acciones sin momentum, por tener menos de un año de precios, sin datos financieros o sin datos técnicos quedan fuera y
   se listan).
5. **Markowitz** sobre las `top_n` (10) primeras, sin posiciones cortas y con un máximo de `w_max` por acción, un mínimo de `w_min` en las que se compran (0 o al menos `w_min`; se quitan de a una las de menor peso y se reoptimiza, una heurística) y de `sector_max` por sector (el sector sale de Yahoo; si con los
   sectores de las 10 acciones no se puede invertir todo, el tope se sube lo mínimo necesario y la web lo avisa). Tres carteras: máximo
   retorno con volatilidad anual de hasta `vol_target`, máximo Sharpe y mínima varianza (si el riesgo objetivo es menor que la
   mínima volatilidad posible, la primera se omite y la web lo avisa). La covarianza es la de Ledoit-Wolf de los últimos 252
   días; el retorno esperado de cada acción es su retorno de los últimos 252 días (limitado a ±100%) con un peso de
   `mu_shrink` más el resto en un retorno de largo plazo (`risk_free` + `equity_premium`), porque el retorno pasado de una
   sola acción es muy ruidoso y el de las líderes de momentum, desmesurado. **Los retornos esperados son una suposición: los
   pesos salen sobre todo del riesgo y deben leerse como orientativos.**

Límites: los datos financieros son una foto (no hay histórico, así que no se puede probar si el score habría funcionado); los
indicadores técnicos de tendencia se parecen mucho al momentum, así que el score final pesa dos veces ideas parecidas;
Yahoo puede tener datos faltantes o desactualizados (el flujo de caja libre de los últimos 12 meses, en particular, a veces no
coincide con los estados anuales); los promedios de rankings tratan igual a todos los indicadores; y el
S&P 500 actual no incluye a las empresas que salieron del índice.

### ETFs por gestora (`topwx etfq`)

Los ETFs de **iShares, Vanguard, SPDR (State Street), Invesco y
Schwab** rankeados por momentum **y por calidad** (costo y tamaño), **sin backtest**. Es la primera fase del modelo
multi-factor de [`docs/modelo-multifactor-etfs.md`](docs/modelo-multifactor-etfs.md): solo TER y AUM. Va sin bonos, preferentes ni divisas.

```
topwx etfq                # corre todo y guarda el resultado (la web lo muestra en «ETFs por gestora»)
topwx etfq --top-n 30     # más filas en la consola (el JSON del sitio trae todos)
topwx pipeline --skip-etfq
```

**De dónde sale cada dato.** Todo viene de Yahoo Finance: las páginas de las gestoras bloquean las descargas automáticas, y el
screener de Yahoo filtra por gestora (`fundFamily`) y trae en la misma consulta la lista de ETFs de EE. UU., el TER
(`netExpenseRatio`, en % anual) y el AUM (`netAssets`, en US$). La categoría (Morningstar, p. ej. «Large Blend») sale de `Info` y
se guarda en SQLite (`[etfq] category_ttl_days`). Los nombres de las gestoras son los de Yahoo (`[etfq] families`).

**Categorías excluidas.** Los ETF cuya categoría es de bonos, gobierno, municipales, préstamos bancarios, «Target Maturity»,
«Preferred Stock», «Single Currency» o «Trading--Miscellaneous» (índice del dólar) se descartan antes de bajar precios: no se
rankean, no influyen en las posiciones ni se cuentan como listados. Los convertibles, los fondos mixtos, las materias primas y los
ETF sin categoría en Yahoo se mantienen.

**Fallos al consultar la categoría.** Solo se guarda como vacía la categoría que Yahoo contesta que no tiene; una consulta fallida no se
guarda y vale la categoría vencida, si la hay. Sin ella el ETF queda fuera de esa corrida (podría ser de bonos), con `TOP-GES-002`; la
referencia libre de riesgo se sigue restando. Si son más del 5 % de los ETFs, `topwx etfq` falla con `TOP-GES-003` y no se publica.

**Score.**
1. **Momentum:** retorno ajustado por riesgo. Para cada plazo de `[etfq] horizons_months` (3, 6 y 12 meses por defecto):
   `(retorno del plazo - retorno de la referencia libre de riesgo) / (volatilidad anual x raíz(meses/12))`; el score es el
   promedio de esos cocientes. La referencia es `[etfq] risk_free_ticker` (VUSB, bonos ultracortos): sin restarla, un ETF casi sin
   riesgo ganaría siempre. Aunque es de bonos, sus precios se bajan y se restan; solo no aparece en el ranking. Los ETFs de tipo efectivo (volatilidad anual menor a `[etfq] min_vol`) no rankean. Se calcula para
   todos los ETFs de las cinco gestoras, sin bonos, preferentes ni divisas.
2. **Filtro de elegibilidad:** un ETF con TER mayor que `[etfq] max_ter` o AUM menor que `min_aum_millions` queda fuera del ranking
   final (se ve en la web con su motivo). Un dato que falta no excluye.
3. **Posiciones (0-100):** el momentum se compara con todos los ETFs elegibles; el TER (menos es mejor) y el AUM (más es mejor), con los
   de **su misma categoría, sea cual sea la gestora** (así VOO, IVV y SPY compiten entre sí). Se usan posiciones y no Z-scores
   para que unos pocos ETFs enormes no compriman a los demás.
4. **Calidad** = promedio ponderado de las posiciones de TER y AUM (`quality_weights`, 4 y 1 por defecto). Un ETF sin uno de los
   dos usa solo el otro; sin ninguno no tiene score final.
5. **Final** = `(1 - quality_weight)` × momentum + `quality_weight` × calidad (25 % de calidad por defecto).

Las limitaciones están en [`docs/modelo-multifactor-etfs.md`](docs/modelo-multifactor-etfs.md): la categoría de Yahoo es un dato de hoy,
el TER es el último informado y los pesos no están validados (no hay backtest). Un ETF sin historia suficiente para el plazo más largo,
con huecos o de tipo efectivo no entra (se cuenta en la web). Un aviso `TOP-GES-001` indica que una gestora no devolvió ETFs.

## Configuración (`backend/config.toml`)

Los valores de la columna «Por defecto» son los que se usan si la clave no está en el archivo; el `config.toml`
incluido puede traer otros. Las secciones `[sector]` y `[panel.*]` (Panel SP500: precios, SEC, fundamentales, indicadores, screening, riesgo, carteras)
se documentan en sus apartados; los valores por defecto del panel, con la lista de métricas XBRL y de gestores, están en `src/config/panel.toml`.
Un `backend/config.local.toml` (ignorado por git) se superpone a `config.toml` clave por clave.

| Sección | Clave | Por defecto | Descripción |
|---|---|---|---|
| `[data]` | `history_years` | `12` | Años de histórico a descargar (composición y precios) |
| | `db_path` | `"data/topwx.db"` | Base SQLite |
| | `historical_url` | CSV de `hanshof` | Composición histórica del S&P 500 |
| | `wikipedia_url`, `wikipedia_changes_url` | páginas de Wikipedia | Lista actual y altas/bajas del índice |
| | `user_agent` | `"Mozilla/5.0"` | User-Agent de las descargas a Wikipedia |
| | `http_timeout`, `historical_timeout` | `30`, `60` | Timeouts HTTP en segundos (Wikipedia / CSV histórico) |
| | `batch_size` | `100` | Tickers por lote al pedir precios a Yahoo |
| | `shares_workers` | `8` | Descargas en paralelo (momentum, visor, desviación, ETFs) |
| | `price_overlap_days`, `stale_days`, `price_drift_tolerance` | `7`, `30`, `0.0001` | Actualización incremental: días de solape, días sin cotizar para dar un ticker de baja y diferencia que fuerza a rebajarlo completo |
| | `no_data_ttl_days` | `30` | Días que no se vuelve a pedir un ticker que Yahoo dijo que no existe o está dado de baja (`0` = pedirlos siempre) |
| `[momentum]` | `output` | `"output/momentum.json"` | JSON del momentum residual que lee `topwx site` |
| | `years` | `5` | Años de precios diarios que se bajan (la regresión y la formación usan unos 4) |
| | `formation_months`, `skip_months` | `12`, `1` | Ventana de la señal y meses recientes que se omiten: 12 y 1 dan «t-12 a t-2» |
| | `regression_months` | `36` | Meses de la regresión contra los factores |
| | `risk_adjusted` | `true` | Ordena por la señal en unidades de riesgo residual (residuo acumulado ÷ desviación de los residuos); `false` ordena por el residuo a secas |
| | `vol_days` | `60` | Ruedas de la volatilidad realizada con que se ponderan las acciones |
| | `min_coverage` | `0.8` | Fracción mínima de las acciones del índice que debe tener señal |
| `[[momentum.portfolios]]` | `top_n`, `max_weight`, `max_sector_weight` | `10`, `0.15`, `0.30` y `20`, `0.08`, `0.25` | Una cartera por entrada, en el orden en que la muestra la página: acciones, tope de peso por acción (`top_n x max_weight` debe sumar al menos 1) y tope por sector (que además fija el cupo de `floor(top_n x tope)` acciones por sector) |
| `[tickers.aliases]` | `VIEJO = "NUEVO"` | 6 renombres | Unifica símbolos renombrados |
| `[output]` | `report_json` | `"output/report.json"` | JSON de datos (ETFs y modelo por score) que lee `topwx site` |
| | `history_file` | `"history/history.json"` | Historial de las carteras de momentum y de los ETFs, versionado en git (ver [Historial en JSON](#historial-en-json)); `""` = desactivado |
| | `log_dir` | `"log"` | Carpeta de los logs |
| | `log_file`, `console_log`, `log_days`, `log_max_mb` | `topwx.log`, `topwx_console.log`, `7`, `10` | Log de depuración, copia de la consola, y días y MB que se conservan de cada uno |
| `[etfq]` | `trading_days_per_month` | `21` | Ruedas por mes para convertir meses en ventana de ranking |
| | `horizons_months` | `[3, 6, 12]` | Plazos del retorno ajustado por riesgo; el score es el promedio de sus cocientes |
| | `min_vol` | `0.01` | Volatilidad anual mínima para entrar al ranking (1%): los ETFs por debajo son de tipo efectivo (letras del Tesoro, bonos ultracortos) y quedan fuera; `0` = rankear todos |
| | `risk_free_ticker` | `"VUSB"` | ETF cuyo retorno se resta al de cada ETF (referencia libre de riesgo); `""` = no restar |
| | `families` | iShares, Vanguard, State Street Investment Management (SPDR), Invesco y Schwab ETFs | Gestoras a incluir, como `[[etfq.families]]` con `name` (el `fundFamily` de Yahoo) y `label` (el nombre que se muestra) |
| | `top_n` | `20` | Cuántos ETFs se muestran en la consola (el JSON del sitio trae todos) |
| | `max_ter` | `0.50` | TER máximo en % anual para ser elegible; `0` = sin tope |
| | `min_aum_millions` | `100` | AUM mínimo en millones de US$ para ser elegible; `0` = sin mínimo |
| | `quality_weight` | `0.25` | Peso de la calidad en el score final (0-1); el resto es momentum |
| | `quality_weights` | `[4, 1]` | Peso del TER y del AUM dentro de la calidad |
| | `category_ttl_days` | `30` | Días que se reutiliza la categoría guardada de cada ETF |
| `[quant]` | `weights` | `[1, 1, 1]` | Peso de cada score en el final: momentum, salud financiera y técnico |
| | `health_weights` | `[1, 1, 1, 2]` | Peso de cada grupo en el score de salud: rentabilidad, solvencia, liquidez y caja (un grupo sin datos no cuenta) |
| | `top_n` | `10` | Acciones del ranking final sobre las que corre Markowitz |
| | `vol_target`, `w_max`, `sector_max` | `0.20`, `0.25`, `0.40` | Volatilidad anual máxima de la cartera de máximo retorno, y peso máximo por acción y por sector |
| | `w_min` | `0.10` | Peso mínimo de cada posición (0 o al menos `w_min`; `0` lo desactiva) |
| | `w_step` | `0.01` | Los pesos finales se redondean a múltiplos de `w_step` (`0.01` = porcentajes enteros; `0` = sin redondear) |
| | `mu_shrink`, `risk_free`, `equity_premium` | `0.25`, `0.04`, `0.05` | Retorno esperado = `mu_shrink` x retorno de los últimos 12 meses + el resto x (`risk_free` + `equity_premium`); `risk_free` también para el Sharpe |
| | `fundamentals_ttl_days` | `7` | Días que se reutilizan los datos financieros descargados |

## Salidas y depuración

### Reportes

El backend no genera reportes HTML: los resultados se ven en el sitio (`topwx site`) y por consola.

### Consola

El log y la salida de terminal son propios (`src/logx.rs`): escriben a la consola y a dos archivos de `[output] log_dir` (el detalle y
el espejo de lo que se ve en la terminal), y `src/console.rs` arma el resumen del momentum y de las etapas del Panel. Los avisos y
errores llevan el código `TOP-XXX-NNN` del catálogo de `src/errs.rs`. La salida de la terminal es texto plano.

Las tablas de selecciones tienen una fila por rebalanceo: `Fecha`, los tickers `#1`..`#N` con su retorno,
`Cap. aprox. (US$ B)` (informativa), `Capital (US$)` (valor al entrar a esa fila) y `Gan/Pérd` (acumulado
vs. el capital inicial, en verde si es positivo). Se puede desactivar el color con la variable `NO_COLOR=1`.

Los títulos y marcos de los resúmenes (cada paso del pipeline, `RESUMEN` y `RESUMEN DE AVISOS Y ERRORES`) salen en
**verde**. Los avisos del log salen en **amarillo** y los errores en **rojo** (incluidos los mensajes que cortan un
comando). Solo si la salida es una terminal: al redirigir a archivo o pipe, o con
`NO_COLOR=1`, va sin color. El archivo de log nunca lleva códigos de color.

Al terminar cada comando (y `topwx pipeline`, con los de todos sus pasos juntos) se imprime un **resumen de avisos y
errores** agrupado por código, con cuántas veces ocurrió, un ejemplo y qué hacer según la tabla de
[códigos de error](#códigos-de-error-y-aviso); los errores van primero. Si no hubo ninguno, no se imprime nada.

### Historial en JSON

La base SQLite es **solo caché**: todo lo que contiene se puede volver a bajar o calcular, salvo el historial de
`momentum_picks` y `etf_scores` (de ahí salen la comparación con la cartera anterior y el seguimiento). Ese historial se guarda además en `backend/history/history.json`, que **sí se versiona en git**:

- Al terminar cualquier comando que exporta (`momentum`, `etfq`, `quant`, `export`, `pipeline`) se reescribe el
  archivo con el contenido actual de esas dos tablas (una fila por línea, para que `git diff` se lea bien). Si no hubo
  cambios, no se toca.
- Al arrancar cualquier comando, si la base no tiene historial (base nueva, caché de CI perdido) se restaura desde el archivo.
  Si la base ya tiene historial, no se toca.

Así se puede borrar `backend/data/` sin perder nada importante: solo hay que volver a descargar los precios. Para usar el
historial en otro entorno basta con clonar el repositorio.

### SQLite (`backend/data/topwx.db`)

| Tabla | Contenido |
|---|---|
| `constituents_history` | Composición histórica (CSV) |
| `index_changes` | Altas y bajas de Wikipedia |
| `constituents_current` | Lista actual de Wikipedia |
| `prices` | Precios ajustados por ticker y fecha |
| `no_data_tickers` | Tickers que Yahoo dijo que no existen o están dados de baja y la fecha de consulta (no se vuelven a pedir durante `no_data_ttl_days`) |
| `meta` | Fechas de descarga y rango de precios (control del caché) |
| `etf_scores` | Histórico del ranking de ETFs de Vanguard por corrida (fecha de datos, posición, score, volatilidad, caída máxima, distancia a la SMA200, retornos por plazo). Ya no se escribe: se conserva por el historial en git |
| `etfq_category` | Categoría de cada ETF de las gestoras y el día en que se bajó (caché de `[etfq] category_ttl_days`) |
| `etfq_runs` | Último resultado de los ETFs por gestora (JSON: ranking con momentum, TER, AUM y calidad) |
| `fundamentals` | Últimos datos financieros descargados de cada empresa (JSON) y su fecha |
| `ohlcv` | Apertura, máximo, mínimo, cierre ajustado y volumen diarios del último año y medio de cada acción del S&P 500 (para los indicadores técnicos) |
| `quant_runs` | Último resultado del modelo por score (JSON: ranking y Markowitz) |
| `momentum_picks` | Carteras de `topwx momentum` (fecha de la señal, cartera por cantidad de acciones, ticker, sector, señal, peso y precio) |

### Limpieza de la base

`topwx prune` (que `topwx pipeline` corre como último paso; se omite con `--skip-prune`) borra:

- los precios anteriores a la ventana de `[data] history_years`;
- los datos de caché ya vencidos (datos financieros y tickers sin datos), y luego compacta
  la base;
- los archivos de `[price_cache] dir` sin cambios en 90 días (instrumentos que ya no están en ninguna lista) y los temporales viejos.

No se toca `momentum_picks` ni `etf_scores` (historial del momentum y de los ETFs: de ahí salen la comparación con la
cartera anterior y el seguimiento; pesan muy poco) ni los precios dentro de la
ventana. Los logs de `log/` se recortan solos (ver Depuración).

### Depuración

Cada ejecución agrega sus líneas a `log/topwx.log` (un solo archivo) con nivel DEBUG: respuestas HTTP, forma de las
tablas, tickers sin datos, filtros de capitalización y retornos por período. Al abrirlo se borra lo que pase de `log_max_mb` MB (10 por defecto) y las entradas con más de
`log_days` días (7 por defecto); la consola muestra solo el nivel INFO. `log/topwx_console.log` guarda lo mismo que sale por consola (INFO, tablas y resúmenes, sin colores),
con una línea de fecha al inicio de cada corrida, y se limpia igual. Los avisos y errores llevan un ID estable (`TOP-NET-007: ...`).

## Códigos de error y aviso

Cada aviso, error y excepción del proyecto lleva un ID estable al principio del mensaje, al estilo de Oracle
(`ORA-00942`):

```
2026-10-20 15:31:22,327 [WARN] TOP-NET-007: 3 tickers con error de Yahoo
```

Formato: `TOP-<ÁREA>-<NNN>`.

| Área | Qué cubre |
|---|---|
| `CFG` | Configuración |
| `NET` | Descargas (Yahoo, GitHub, Wikipedia) |
| `DAT` | Calidad y faltantes de datos |
| `MOM` | Momentum residual |
| `ETF` | Referencia libre de riesgo de los ETFs |
| `GES` | ETFs por gestora |
| `QNT` | Modelo por score |
| `EVA` | Evaluador de empresas |

**Aviso** = se continúa con lo que haya. **Error** = la operación se corta o falla.

Para buscar en el log: `grep TOP-NET backend/log/topwx.log`.

| ID | Nivel | Qué significa | Qué hacer |
|---|---|---|---|
| `TOP-CFG-001` | Aviso | No existe el archivo de configuración | Se usan los valores por defecto. Crea config.toml o pasa --config con la ruta correcta. |
| `TOP-CFG-004` | Error | Sección o clave desconocida en la configuración | Casi siempre es un typo en config.toml: compáralo con backend/config.toml. |
| `TOP-CFG-005` | Error | Valor inválido en la configuración | Corrige en config.toml las claves que indica el mensaje (por ejemplo `batch_size` o `months` en 0, o una fracción fuera de 0 a 1). |
| `TOP-NET-001` | Error | Falló la descarga de la composición del índice | Revisa la conexión; se usa lo guardado en SQLite. Reintenta o usa --no-cache. |
| `TOP-NET-002` | Aviso | Se usa la composición guardada en SQLite | Los datos pueden estar desactualizados; vuelve a correr cuando haya conexión. |
| `TOP-NET-004` | Error | No se encontró la tabla de cambios en Wikipedia | Es probable que Wikipedia cambiara el formato de la página; hay que ajustar el lector. |
| `TOP-NET-005` | Error | Yahoo limitó las solicitudes (rate limit) y quedaron tickers sin datos | Ya se reintentó con espera. Vuelve a correr más tarde; los tickers afectados no entran en el ranking. |
| `TOP-NET-006` | Aviso | Yahoo limitó las solicitudes; se reintenta tras una espera | No requiere acción: si el reintento funciona no se pierde nada. |
| `TOP-NET-007` | Aviso | Yahoo informó un error al descargar | Revisa el mensaje original; los tickers afectados pueden quedar sin datos. |
| `TOP-DAT-001` | Aviso | Filas con fecha no interpretable en la tabla de cambios | Se ignoran. Si son muchas, el formato de la fuente cambió. |
| `TOP-DAT-005` | Aviso | Sin datos financieros para algunos tickers | Quedan fuera del score de salud y del ranking final; suele ser un límite de Yahoo o un ticker nuevo. Vuelve a correr más tarde. |
| `TOP-DAT-006` | Aviso | Sin precios de apertura, máximo, mínimo o volumen para algunos tickers | Quedan fuera del score técnico y del ranking final; suele ser un límite de Yahoo o un ticker nuevo. Vuelve a correr más tarde. |
| `TOP-DAT-007` | Error | La base SQLite es de una versión más nueva del programa | Actualiza el código (git pull) o usa otra base en [data] db_path; no se modifica la base. |
| `TOP-ETF-005` | Aviso | La referencia libre de riesgo no está disponible | El score se calcula sin restarla (los ETFs casi sin riesgo quedan arriba). Revisa [etfq] risk_free_ticker: debe ser un ETF de las gestoras y tener historia completa. |
| `TOP-GES-001` | Aviso | Una gestora no devolvió ETFs | Yahoo falló o no conoce ese nombre. Revisa `[etfq] families`: `name` debe ser el `fundFamily` de Yahoo (p. ej. 'iShares'). Las demás gestoras siguen. |
| `TOP-GES-002` | Aviso | ETFs sin categoría | Yahoo no contestó la categoría y no había una guardada: esos ETFs quedan fuera de la corrida. Se reintenta en la próxima. |
| `TOP-GES-003` | Error | Ningún ETF de las gestoras se pudo rankear | Revisa la conexión y `[etfq] families`; los ETFs nuevos entran cuando acumulan historia para el plazo más largo. También si Yahoo no contesta la categoría de más del 5 % de los ETFs: vuelve a correr más tarde. |
| `TOP-MOM-001` | Error | Sin precios de los ETF que arman los factores del momentum residual | Se necesitan SPY, IWM, IWD, IWF y ^IRX. Suele ser un límite de Yahoo: reintenta más tarde. |
| `TOP-MOM-002` | Error | Pocos meses de precios para la regresión del momentum residual | La señal necesita `[momentum] regression_months` + 2 cierres de mes. Sube `[momentum] years`. |
| `TOP-MOM-003` | Error | Muy pocas acciones con señal de momentum | No se guardó el resultado para no reemplazar el anterior con uno incompleto. Suele ser un límite de Yahoo: reintenta más tarde o baja `[momentum] min_coverage`. |
| `TOP-MOM-004` | Aviso | Acciones sin sector en la lista de empresas | Entran al momentum como «Sin sector»: comparten un solo tope de sector. |
| `TOP-QNT-001` | Error | No hay acciones suficientes para el ranking del modelo por score | Descarga más historia (`--no-cache`) o baja `[quant] top_n`; revisa también `TOP-DAT-005`. |
| `TOP-EVA-001` | Aviso | Empresas sin datos fundamentales en Yahoo | Quedan fuera del evaluador y se reintentan en la próxima corrida. |
| `TOP-EVA-003` | Aviso | Una de las listas de empresas está vacía | El evaluador sigue con las demás. Para el S&P 500, corre antes `topwx quant` o el pipeline completo; si no quieres ese universo, pon `[evaluator] sp500 = false`. |
| `TOP-EVA-002` | Error | Se obtuvieron datos de muy pocas empresas | No se guardó el resultado para no reemplazar el anterior con uno incompleto. Suele ser un límite de Yahoo: reintenta más tarde o baja `[evaluator] min_coverage`. |
| `TOP-VIS-001` | Error | No se pudo bajar el historial de SPY | SPY es la referencia de beta y de los rendimientos relativos. Revisa la conexión o reintenta más tarde (suele ser un límite de Yahoo). |
| `TOP-VIS-002` | Error | El screener de Yahoo no devolvió instrumentos | Revisa la conexión y `[visor]` (`cap_min_billions`, `etf_top`, `etf_aum_min_millions`); reintenta más tarde. |
| `TOP-VIS-003` | Aviso | Instrumentos sin historial en Yahoo | Quedan fuera de la tabla; se reintentan en la próxima corrida. |
| `TOP-VIS-004` | Error | Se obtuvieron datos de muy pocos instrumentos | No se guardó el resultado para no reemplazar el anterior con uno incompleto. Suele ser un límite de Yahoo: reintenta más tarde o baja `[visor] min_coverage`. |
| `TOP-DES-001` | Aviso | No se pudo calcular un universo del canal de desviación | Se conserva el resultado anterior de ese universo y se sigue con los demás. Revisa la conexión o reintenta más tarde. |
| `TOP-DES-002` | Aviso | Instrumentos sin precios en Yahoo para el canal de desviación | Quedan fuera del ranking; se reintentan en la próxima corrida. |
| `TOP-DES-003` | Error | Se obtuvieron precios de muy pocos instrumentos del universo | No se guardó el universo para no reemplazar el anterior con uno incompleto. Suele ser un límite de Yahoo: reintenta más tarde o baja `[desviacion] min_coverage`. |
| `TOP-DES-004` | Error | No se pudo calcular ningún universo del canal de desviación | Revisa la conexión y el log de la corrida; reintenta más tarde. |
| `TOP-SEC-001` | Aviso | ETF sectoriales sin precios en Yahoo | Quedan fuera de la señal y del seguimiento; se reintentan en la próxima corrida. |
| `TOP-SEC-002` | Error | Se obtuvieron precios de muy pocos ETF sectoriales | No se guardó el resultado para no reemplazar el anterior con uno incompleto. Suele ser un límite de Yahoo: reintenta más tarde o baja `[sector] min_coverage`. |
| `TOP-PAN-001` | Error | Falta el contacto para la SEC | La SEC exige identificarse con «Nombre correo@dominio.com». Define la variable de entorno `SEC_USER_AGENT` (en GitHub, el secreto del mismo nombre) o `[panel.sec] user_agent` en `config.local.toml`. |
| `TOP-PAN-002` | Aviso | Símbolos sin datos en el Panel SP500 | Quedan fuera del panel; se reintentan en la próxima corrida. El detalle de cada causa está en el log. |
| `TOP-PAN-003` | Error | Se superó el máximo de símbolos fallidos de una etapa del Panel SP500 | No se guardó la etapa para no reemplazar el resultado anterior con uno incompleto. Suele ser un límite de Yahoo o de la SEC: reintenta más tarde o sube `[panel] max_failed`. |
| `TOP-PAN-004` | Error | Falta un archivo de una etapa anterior del Panel SP500 | Corre antes las etapas que lo generan: `topwx panel precios sec` (o sin etapas, para correr todas). |
| `TOP-PAN-005` | Aviso | No se pudo leer el 13F de un gestor | Se omite ese trimestre o gestor; el resto de las carteras se publica igual. |
| `TOP-PAN-006` | Aviso | Dato del Panel SP500 a revisar | No se alteró ni se rellenó: el campo queda vacío o el símbolo fuera del cálculo, y el motivo está en el log. |
| `TOP-SEC-003` | Error | No se pudo calcular la señal o el seguimiento de sectores | Faltan datos: la señal necesita `[sector] lookback` + 2 meses cerrados y el seguimiento 55 sesiones. Sube `[sector] years` o reintenta más tarde. |

## Estructura y desarrollo

```
backend/           # Rust: momentum residual, ranking de ETFs, modelo por score, evaluador de empresas, visor, datos del sitio y base SQLite
  config.toml         # configuración
  history/            # datos que se versionan en git: el historial
  src/                 # línea de comandos (main.rs, commands.rs) y la lógica, un módulo por responsabilidad (src/site genera los datos del sitio)
  testdata/            # valores de referencia calculados con herramientas externas
  output/             # JSON de datos que lee topwx site (report.json, evaluator.json, visor.json, sector.json); se crea solo
frontend/             # app Lit (esbuild) del sitio; public/data y el resto de public/ los genera topwx site (no se versionan)
```

| Comando | Para qué sirve |
|---|---|
| `topwx momentum` | Momentum residual: las carteras de hoy (10 y 20 acciones) del S&P 500 por señal 12-2 sobre residuos de mercado, tamaño y valor, ponderadas por el inverso de la volatilidad; escribe `output/momentum.json` |
| `topwx etfq` | ETFs de iShares, Vanguard, SPDR, Invesco y Schwab: momentum y calidad (TER y AUM) dentro de su categoría |
| `topwx quant` | Modelo por score: scores de momentum, de salud financiera y técnico del S&P 500 y Markowitz sobre las mejores |
| `topwx evaluator` | Evaluador de empresas: análisis fundamental del S&P 500; escribe `output/evaluator.json` |
| `topwx visor` | Visor: rendimientos, riesgo y comparación contra SPY de las acciones grandes y los ETFs de mayor AUM; escribe `output/visor.json` |
| `topwx desviacion` | Canal de desviación estándar del S&P 500, ETF e IPSA; escribe `output/desviacion/` |
| `topwx panel` | Panel SP500: precios, fundamentales de la SEC, indicadores, carteras 13F y análisis; escribe `output/panel/` |
| `topwx sector` | Sectores: señal de rotación mensual y tendencia de los 11 ETF sectoriales SPDR; escribe `output/sector.json` |
| `topwx pipeline` | Pipeline completo: momentum residual + ETFs + modelo por score + evaluador + visor + desviación estándar + sectores + panel SP500 + JSON + datos del sitio + limpieza |
| `topwx prune` | Limpieza de lo viejo: caché vencida, precios fuera de la ventana y archivos de precios en desuso (el pipeline la corre al final) |
| `topwx site` | Genera los datos del sitio en `frontend/` (app Lit) |
| `topwx web` | Arma la SPA estática en `frontend/dist` con esbuild; con `--servir` la sirve en este equipo y con `--probar` solo corre sus pruebas |
| `topwx export` | Escribe el JSON en `output/report.json` (lo hacen solos los comandos al terminar) |
| `backend/data/`, `backend/log/` | Base SQLite y logs; se crean solos |

El detalle de los módulos de `backend/src/` (config, db, repo, yahoo, market, momentum, etf, etfq, quant,
report, cleanup, pipeline...) está en [`backend/README.md`](backend/README.md).

**Sitio: datos (`backend/src/site/`)**

| Archivo | Responsabilidad |
|---|---|
| `mod.rs` | Lee los JSON (`load_inputs`), arma los datos de cada página y los escribe en `frontend/` (`build`); si falta un JSON, la página lo avisa. Escribe los JSON con números `1` y no `1.0` |
| `shell.rs` | Cáscara común: encabezado, pestañas en ocho grupos (Análisis fundamental, Desviación estándar, ETFs, Acciones por score, Momentum, Panel SP500, Sectores y Visor), Home / About / tema, subtítulo y pie (fecha de generación y aviso de que no es una recomendación de inversión) |
| `momentum.rs` | Momentum residual: una tabla por cartera (10 y 20 acciones, una debajo de la otra) con cambios, peso por sector y seguimiento; las celdas numéricas llevan su valor crudo para el CSV |
| `etfq.rs`, `quant.rs` | ETFs por gestora y modelo por score (cómo se calcula, Markowitz y ranking) |
| `evaluator.rs`, `flows.rs`, `src/xlsx.rs` | Evaluador: listado, ficha de cada empresa (`empresas/<TICKER>.json`), diagramas de flujos (Sankey en SVG) y exportación a Excel |
| `pages.rs` | About, Sectores (pasa `output/sector.json` como cuerpo) y Desviación estándar (copia `output/desviacion/` a `public/desviacion/` y arma el selector de universos) |
| `panel.rs` | Panel SP500: lee `output/panel/web/`, arma el cuerpo de cada página, la ficha de cada empresa (con medianas del sector, comparables y gestores) y la cartera de cada gestor en `public/panel/` |
| `table.rs` | Piezas comunes de las tablas (encabezados, filas, celdas) y las filas de las tablas grandes, que van a `public/tablas/<nombre>.json` (claves cortas que lee `table.js`) |
| `visor.rs` | Visor: la página lleva solo pestañas y encabezados; cada sección va a `public/visor/<sección>.json` con las celdas ya formateadas y los valores crudos para filtrar, ordenar y descargar CSV |
| `fmt.rs` | Formato es-AR (porcentajes, dinero, miles) |

**Sitio: armado (`backend/src/web/`)**

| Archivo | Responsabilidad |
|---|---|
| `mod.rs` | Compila `src/` con esbuild, copia `public/`, inyecta la CSP, deja una copia de `index.html` por página y `404.html` en `frontend/dist`, y lo sirve con `--servir` |
| `esbuild.rs` | Obtiene el ejecutable de esbuild (variable `ESBUILD` o descarga a `frontend/.esbuild/` con verificación SHA-512) |
| `pruebas.rs`, `pruebas.html`, `marco.html` | `--probar`: compila las pruebas, las sirve en un puerto local, abre Chrome sin ventana (variable `CHROME` para otro navegador) y recibe los resultados |

**Sitio: presentación (`frontend/`, Lit + esbuild)**

| Ruta | Responsabilidad |
|---|---|
| `index.html` | Plantilla de la página: metas, icono y script de tema |
| `vendor/` | Lit e Inter incluidos en el repositorio (versiones en `vendor/README.md`) |
| `src/main.js`, `app.js`, `rutas.js`, `pages.js` | Arranque, raíz, vista de cada ruta `.html` (carga diferida) y lista de páginas |
| `src/components/AppShell.js`, `Buscador.js` | Cáscara común de todas las páginas y búsqueda global |
| `src/views/*.js` | Una vista por página |
| `src/components/` | Tablas (`DataTable`, `celdas`) y piezas sin estado como funciones de plantilla (`basicos.js`: estados de página, paginador, ayudas, migas y secciones) |
| `src/controllers/` | Controladores de Lit: `Pagina` (JSON de página), `Detalle` (archivo según el hash), `ParamUrl` (estado en la dirección) y `ColumnasEstables` (el ancho de cada columna solo crece, así no se corren al paginar o filtrar) |
| `src/lib/base.js`, `elemento.js`, `estado.js`, `router.js`, `tema.js` | Base de los componentes (Lit sin shadow DOM: los estilos son globales), estado compartido, router sobre la History API y tema claro / oscuro |
| `src/lib/desviacion.js` | Desviación estándar: baja el universo elegido, arma resumen, señales y ranking, y dibuja en SVG el canal de 10, 5, 3 y 1 año de cada instrumento |
| `src/lib/sector.js` | Sectores (con `SectorView.js`): filas de cada gráfico, fechas y SVG de barras horizontales con marcas de hace 5 y 20 días y línea del SPY |
| `src/lib/panel.js`, `panel-graficos.js` | Panel SP500: formatos es-AR, columnas de las tablas, orden, CSV y descripción de cada gráfico (formato de `grafico.js`, con los colores del tema) |
| `src/lib/grafico.js`, `src/components/GraficoSvg.js` | Gráficos en SVG sin bibliotecas: escalas, ejes y formas (puntos, series, barras, calor); el componente los ajusta al ancho, apaga series desde la leyenda y muestra los datos con el puntero, el dedo o las flechas |
| `src/components/PanelTable.js` | Panel SP500: tabla ordenable, con paginación opcional y descarga a CSV |
| `src/views/Panel*View.js` | Panel SP500: Resumen, Screening, Riesgo, Empresas, Ficha (`panel-ficha.html#AAPL`), Carteras y Cartera de un gestor (`panel-cartera.html#slug`) |
| `src/lib/csv.js` | CSV de una tabla de `data/<página>.json` (valor crudo de cada celda, con BOM); lo usa el botón «Descargar CSV» de cada cartera |
| `src/lib/table.js` | Lógica pura de las tablas: filtros, búsqueda, orden y paginación. Las tablas grandes (Modelo por score, ETFs por gestora y Evaluador) bajan sus filas de `tablas/<nombre>.json` y pintan solo la página actual; las chicas (Momentum) llevan las filas en `data/<página>.json` |
| `src/lib/visor.js` | Visor (con `VisorView.js`): baja `visor/<sección>.json` al abrir cada pestaña, filtra, ordena y pinta solo las 12 filas de la página actual |
| `src/lib/empresa.js`, `fetch-json.js` | Clave de la ficha según el hash y descarga de JSON con caché (la ficha incluye los diagramas de flujos) |
| `src/lib/hint-pop.js`, `bunny.js`, `links.js` | Globo de ayuda táctil, conejito del pie y navegación SPA con los enlaces que arma el backend |
| `src/styles/site.css` | Estilos, temas y reglas para móvil (≤ 640 px) |
| `src/**/*.test.js`, `src/pruebas.js` | Pruebas de lógica, componentes y vistas, y el corredor propio que las ejecuta en el navegador (`topwx web --probar`); no se publican |

**Estabilidad del diseño.** Para que nada salte mientras cargan los datos (layout shift): `html` reserva el espacio de la barra de scroll (`scrollbar-gutter: stable`); `.page` ocupa al menos el alto de la pantalla y el pie queda al fondo; la cáscara y el detalle de Desviación reservan su alto antes de que lleguen los datos; el encabezado de una tabla permanece oculto (`thead.sin-datos`, mantiene su espacio) hasta que la tabla tiene datos; y la primera celda de una fila lleva siempre un borde derecho transparente que el hover solo colorea. Al agregar una vista que carga datos tarde, reservar su alto o su ancho de la misma forma.

El sitio está pensado para PC y smartphones: en móvil las pestañas se acomodan en varias filas, las tablas se desplazan de lado con la primera columna fija, los campos y botones tienen tamaño táctil y las ayudas (`?`) se abren con un toque.

Los tests del backend están junto al código (`#[cfg(test)]` en cada módulo) y generan los datos con JSON de ejemplo.

**Agregar algo nuevo.** Un comando: su nombre en `NAMES` y su `run_x` en `backend/src/commands.rs`. Una página del sitio: un módulo en `src/site/` que arma los datos, su paso en `build` (`mod.rs`) y, si lleva pestaña, una entrada en `TABS` (`shell.rs`); las tablas reutilizan `table.rs` y `frontend/src/lib/table.js`.

**Tests.** Backend: un archivo de tests por paquete; no usan red (Yahoo se simula con un servidor local) y los datos son
sintéticos. Los indicadores técnicos, Ledoit-Wolf y Markowitz se comparan contra valores de referencia calculados con herramientas externas.

```
cd backend && cargo test
cd backend && cargo run --release -- web --probar     # frontend, en Chrome, Edge o Chromium
```

**Mantenimiento de los códigos de error.** El catálogo está en `backend/src/errs.rs`. Los IDs no se reutilizan ni se
renumeran; todo aviso o error usa `CODIGO.Msg("texto")` o `CODIGO.Errorf(...)`, y cada código nuevo se documenta en la tabla de arriba.


## Publicación (GitHub Actions y Pages)

`.github/workflows/deploy.yml` corre de lunes a viernes a las 20:00 de Nueva York, a mano (`workflow_dispatch`) y en cada
push a `main`:

1. Restaura la base SQLite desde el caché de Actions (`backend/data`), corre los tests y el pipeline.
2. Hace commit de `backend/history/history.json` y `seguimiento.json` si cambiaron (el commit del bot no
   dispara otra ejecución).
3. Corre las pruebas del sitio (`topwx web --probar`, con el Chrome de la máquina de GitHub), lo arma con `topwx web` (subruta `SITE_BASE` según el nombre del repositorio) y publica `frontend/dist` en GitHub Pages.

El paso del pipeline recibe el secreto `SEC_USER_AGENT` («Nombre correo@dominio.com», Settings > Secrets and variables > Actions). El Panel SP500 es un paso opcional: si el secreto falta o la SEC o Yahoo fallan, ese paso avisa (`TOP-PAN-001` o `TOP-PAN-003`) y el
resto del sitio se publica igual, con las páginas del panel indicando qué comando correr. El panel agrega unos 2 minutos a la corrida.

Requiere activar Settings > Pages > Source = **GitHub Actions**. Si el caché se pierde (GitHub lo borra tras 7 días sin
uso), la siguiente ejecución vuelve a bajar los precios (varios minutos) y restaura el historial desde el JSON. Si el
pipeline falla (por ejemplo, rate limit de Yahoo), no se publica nada y la web sigue con la versión anterior.
