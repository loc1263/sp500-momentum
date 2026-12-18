// Etapa de indicadores: calcula, sin descargar nada, los indicadores por trimestre fiscal y la valoración actual de cada empresa a partir
// de los archivos de las etapas de precios y SEC. Trimestres fiscales, TTM, márgenes, retornos, apalancamiento y crecimiento salen de los
// acumulados reportados (Q, 6M, 9M, FY): trimestre = acumulado − acumulado anterior y TTM = FY previo − acumulado previo + acumulado
// actual. No se interpola ni se estima: un dato que falta deja vacío el resultado que depende de él (NaN).
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::{BTreeMap, HashMap};
use std::time::Instant;

use anyhow::{anyhow, bail, Result};
use chrono::{Duration, NaiveDate};

use super::estadistica::{es_nan, zero_si_nan, NAN};
use super::sec::{CONCEPTO_BALANCE, CONCEPTO_DILUIDA, CONCEPTO_PORTADA};
use super::{escribir_csv, leer_csv, miles, Informe, Opciones, FECHA, FILE_ACCIONES, FILE_FUNDAMENTALES, FILE_INDICADORES, FILE_PRECIOS, FILE_SPLITS, FILE_VALORACION};
use crate::config::{Config, FundPeriod, Indicators};
use crate::{dateutil, errs, logx};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Formato {
    /// Sin decimales.
    Monto,
    /// Con los decimales de `[panel.indicators] decimals`.
    Ratio,
}

use Formato::{Monto, Ratio};

/// Columnas de sp500_indicadores.csv, en orden. Los montos van en USD.
pub const COLUMNAS_INDICADORES: [(&str, Formato); 37] = [
    ("Revenue_Q", Monto), ("GrossProfit_Q", Monto), ("OperatingIncome_Q", Monto), ("NetIncome_Q", Monto), ("OperatingCashFlow_Q", Monto),
    ("FCF_Q", Monto), ("Revenue_TTM", Monto), ("GrossProfit_TTM", Monto), ("OperatingIncome_TTM", Monto), ("EBITDA_TTM", Monto),
    ("NetIncome_TTM", Monto), ("OperatingCashFlow_TTM", Monto), ("CapEx_TTM", Monto), ("FCF_TTM", Monto), ("DividendsPaid_TTM", Monto),
    ("ShareRepurchases_TTM", Monto), ("TotalDebt", Monto), ("NetDebt", Monto), ("GrossMargin", Ratio), ("OperatingMargin", Ratio),
    ("EBITDAMargin", Ratio), ("NetMargin", Ratio), ("PretaxMargin", Ratio), ("FCFMargin", Ratio), ("ROE", Ratio), ("ROA", Ratio),
    ("AssetTurnover", Ratio), ("CurrentRatio", Ratio), ("DebtToEquity", Ratio), ("LiabilitiesToAssets", Ratio), ("EquityToAssets", Ratio),
    ("NetDebtToEBITDA", Ratio), ("InterestCoverage", Ratio), ("EffectiveTaxRate", Ratio), ("Revenue_YoY", Ratio), ("OperatingIncome_YoY", Ratio),
    ("NetIncome_YoY", Ratio),
];

/// Columnas de sec_fundamentales.csv que necesitan los indicadores.
const REQUERIDAS: [&str; 19] = [
    "Revenue", "GrossProfit", "OperatingIncome", "NetIncome", "DepreciationAmortization", "OperatingCashFlow", "CapEx", "DividendsPaid", "ShareRepurchases",
    "InterestExpense", "IncomeTax", "PretaxIncome", "TotalAssets", "CurrentAssets", "CurrentLiabilities", "TotalLiabilities", "LongTermDebt", "Cash",
    "StockholdersEquity",
];

fn formatear(x: f64, f: Formato, decimales: usize) -> String {
    if es_nan(x) {
        String::new()
    } else if f == Formato::Monto {
        format!("{x:.0}")
    } else {
        format!("{x:.decimales$}")
    }
}

fn parse_fecha(s: &str) -> Result<NaiveDate> {
    NaiveDate::parse_from_str(s, FECHA).map_err(|e| anyhow!("fecha inválida {s:?}: {e}"))
}

// ---- lectura de los archivos intermedios ------------------------------------------------------------------------------------

/// Fila de fundamentales: la fecha de cierre, el tipo de período y el valor de cada columna (NaN si falta).
#[derive(Debug, Clone)]
pub struct FilaF {
    pub fin: NaiveDate,
    pub tipo: String,
    pub v: Vec<f64>,
}

#[derive(Debug, Clone)]
pub struct GrupoF {
    pub simbolo: String,
    pub filas: Vec<FilaF>,
}

pub type Columnas = HashMap<String, usize>;

pub fn leer_fundamentales(ruta: &std::path::Path) -> Result<(Columnas, Vec<GrupoF>)> {
    let recs = leer_csv(ruta, "sec")?;
    let cab = recs.first().ok_or_else(|| anyhow!("{}: vacío", ruta.display()))?;
    let col: Columnas = cab.iter().enumerate().map(|(i, h)| (h.to_string(), i)).collect();
    for n in REQUERIDAS {
        if !col.contains_key(n) {
            bail!("falta la columna {n} en {}", ruta.display());
        }
    }
    let mut grupos: Vec<GrupoF> = Vec::new();
    for rec in &recs[1..] {
        let fin = parse_fecha(rec.get(2).unwrap_or("")).map_err(|e| anyhow!("{e} en {}", ruta.display()))?;
        let v: Vec<f64> = (0..rec.len()).map(|i| if i >= 4 { rec[i].parse().unwrap_or(NAN) } else { NAN }).collect();
        let f = FilaF { fin, tipo: rec[3].to_string(), v };
        match grupos.last_mut() {
            Some(g) if g.simbolo == rec[0] => g.filas.push(f),
            _ => grupos.push(GrupoF { simbolo: rec[0].to_string(), filas: vec![f] }),
        }
    }
    Ok((col, grupos))
}

/// Serie de un símbolo: fechas ascendentes, Close sin ajustar por dividendos y AdjClose.
#[derive(Debug, Clone, Default)]
pub struct PreciosSimbolo {
    pub fechas: Vec<NaiveDate>,
    pub close: Vec<f64>,
    pub adj: Vec<f64>,
}

pub fn leer_precios(ruta: &std::path::Path) -> Result<HashMap<String, PreciosSimbolo>> {
    let recs = leer_csv(ruta, "precios")?;
    let mut mapa: HashMap<String, PreciosSimbolo> = HashMap::new();
    for rec in recs.iter().skip(1) {
        let (Ok(cl), Ok(aj)) = (rec[2].parse::<f64>(), rec[3].parse::<f64>()) else { continue };
        let d = parse_fecha(&rec[1]).map_err(|e| anyhow!("{e} en {}", ruta.display()))?;
        let s = mapa.entry(rec[0].to_string()).or_default();
        s.fechas.push(d);
        s.close.push(cl);
        s.adj.push(aj);
    }
    Ok(mapa)
}

#[derive(Debug, Clone, Copy)]
pub struct Split {
    pub fecha: NaiveDate,
    pub ratio: f64,
}

pub fn leer_splits(ruta: &std::path::Path) -> Result<HashMap<String, Vec<Split>>> {
    let recs = leer_csv(ruta, "precios")?;
    let mut mapa: HashMap<String, Vec<Split>> = HashMap::new();
    for rec in recs.iter().skip(1) {
        let Ok(ratio) = rec[2].parse::<f64>() else { continue };
        let fecha = parse_fecha(&rec[1]).map_err(|e| anyhow!("{e} en {}", ruta.display()))?;
        mapa.entry(rec[0].to_string()).or_default().push(Split { fecha, ratio });
    }
    Ok(mapa)
}

/// Cifra de acciones en circulación de la portada de un informe (dei).
#[derive(Debug, Clone)]
pub struct Portada {
    pub fin: NaiveDate,
    pub presentado: NaiveDate,
    pub accession: String,
    pub valor: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct ValorFecha {
    pub fin: NaiveDate,
    pub valor: f64,
}

/// Las tres fuentes del total de acciones: la portada del informe, el balance (por presentación) y el promedio diluido del último
/// trimestre (estado de resultados).
#[derive(Debug, Default)]
pub struct Acciones {
    pub portadas: HashMap<String, Vec<Portada>>,
    pub balances: HashMap<(String, String), Vec<ValorFecha>>,
    pub diluidas: HashMap<String, Portada>,
}

/// Compara (fin, presentado, accession) de forma lexicográfica.
fn menor_portada(a: &Portada, b: &Portada) -> bool {
    (a.fin, a.presentado, &a.accession) < (b.fin, b.presentado, &b.accession)
}

/// Lee sec_acciones.csv; `trimestre` es el rango de días de un trimestre fiscal.
pub fn leer_acciones(ruta: &std::path::Path, trimestre: &FundPeriod) -> Result<Acciones> {
    let recs = leer_csv(ruta, "sec")?;
    let mut a = Acciones::default();
    for rec in recs.iter().skip(1) {
        let (simbolo, concepto, inicio, fin, valor, presentado, accession) = (&rec[0], &rec[1], &rec[2], &rec[3], &rec[4], &rec[5], &rec[6]);
        let Ok(v) = valor.parse::<f64>() else { continue };
        let Ok(fin_t) = parse_fecha(fin) else { continue };
        match concepto {
            CONCEPTO_DILUIDA => {
                let Ok(inicio_t) = parse_fecha(inicio) else { continue };
                let dias = (fin_t - inicio_t).num_days();
                if dias < trimestre.min_days || dias > trimestre.max_days {
                    continue;
                }
                let pres = parse_fecha(presentado).map_err(|e| anyhow!("{e} en {}", ruta.display()))?;
                let nueva = Portada { fin: fin_t, presentado: pres, accession: accession.to_string(), valor: v };
                if a.diluidas.get(simbolo).is_none_or(|ant| menor_portada(ant, &nueva)) {
                    a.diluidas.insert(simbolo.to_string(), nueva);
                }
            }
            CONCEPTO_PORTADA => {
                let pres = parse_fecha(presentado).map_err(|e| anyhow!("{e} en {}", ruta.display()))?;
                a.portadas.entry(simbolo.to_string()).or_default().push(Portada { fin: fin_t, presentado: pres, accession: accession.to_string(), valor: v });
            }
            CONCEPTO_BALANCE if inicio.is_empty() => {
                a.balances.entry((simbolo.to_string(), accession.to_string())).or_default().push(ValorFecha { fin: fin_t, valor: v });
            }
            _ => {}
        }
    }
    Ok(a)
}

// ---- períodos fiscales ------------------------------------------------------------------------------------------------------

/// Solo guarda resultados finitos; una clave ausente es un dato desconocido.
#[derive(Debug, Clone, Default)]
pub struct Valores(pub HashMap<&'static str, f64>);

impl Valores {
    fn poner(&mut self, clave: &'static str, x: f64) {
        if x.is_finite() {
            self.0.insert(clave, x);
        }
    }

    pub fn get(&self, clave: &str) -> f64 {
        self.0.get(clave).copied().unwrap_or(NAN)
    }
}

/// Un ratio solo existe si el denominador es positivo; con denominador nulo o negativo no tiene sentido.
fn ratio(n: f64, d: f64) -> f64 {
    if es_nan(n) || !(d > 0.0) {
        NAN
    } else {
        n / d
    }
}

/// Variación solo si la base es positiva.
fn variacion(actual: f64, previo: f64) -> f64 {
    if es_nan(actual) || !(previo > 0.0) {
        NAN
    } else {
        actual / previo - 1.0
    }
}

fn primero(xs: &[f64]) -> f64 {
    xs.iter().copied().find(|x| !es_nan(*x)).unwrap_or(NAN)
}

#[derive(Debug, Clone)]
pub struct PeriodoFiscal {
    pub fin: NaiveDate,
    pub nombre: String,
    pub v: Valores,
}

fn dias(a: NaiveDate, b: NaiveDate) -> i64 {
    (a - b).num_days()
}

/// Fechas de cierre del año fiscal. Algunas empresas (p. ej. Amazon) presentan en cada 10-Q flujos de 12 meses móviles, que aparecen
/// como períodos anuales en fechas que no son de cierre: se conservan solo los que caen en el cierre más frecuente (con un margen de
/// tolerancia días) y, a igualdad, el más reciente.
fn cierres_fiscales(mut fechas: Vec<NaiveDate>, tolerancia: i64) -> Vec<NaiveDate> {
    fechas.sort();
    fechas.dedup();
    if fechas.is_empty() {
        return fechas;
    }
    let cerca = |a: NaiveDate, b: NaiveDate| {
        let d = (a.ordinal0() as i64 - b.ordinal0() as i64).abs();
        d.min(366 - d) <= tolerancia
    };
    let (mut habitual, mut mejor) = (fechas[0], -1i64);
    for f in &fechas {
        let n = fechas.iter().filter(|g| cerca(*f, **g)).count() as i64;
        if n > mejor || (n == mejor && *f > habitual) {
            (habitual, mejor) = (*f, n);
        }
    }
    fechas.into_iter().filter(|g| cerca(habitual, *g)).collect()
}

use chrono::Datelike;

/// Ubica cada trimestre fiscal respecto del cierre del año fiscal y calcula trimestrales, TTM y ratios.
pub fn calcular_periodos(cfg: &Indicators, col: &Columnas, filas: &[FilaF]) -> Vec<PeriodoFiscal> {
    let pos = &cfg.positions;
    let ultimo = pos.len() - 1;
    let m = |n: &str| col[n];
    let opt = |n: &str| col.get(n).copied();

    // Los períodos anuales con estado de resultados son los candidatos a cierre fiscal; si ninguno lo tiene (datos incompletos) se
    // consideran todos.
    let mut con_resultados = vec![m("Revenue"), m("OperatingIncome"), m("PretaxIncome")];
    if let Some(c) = opt("NetInterestIncome") {
        con_resultados.push(c);
    }
    let (mut candidatos, mut todos_anuales) = (Vec::new(), Vec::new());
    for f in filas {
        if f.tipo != pos[ultimo].period {
            continue;
        }
        todos_anuales.push(f.fin);
        if con_resultados.iter().any(|c| !es_nan(f.v[*c])) {
            candidatos.push(f.fin);
        }
    }
    if candidatos.is_empty() {
        candidatos = todos_anuales;
    }
    let cierres = cierres_fiscales(candidatos, cfg.tolerance_days);
    let Some(ultimo_cierre) = cierres.last().copied() else { return vec![] };
    // Un año fiscal más, sin cierre aún, para ubicar los trimestres ya reportados.
    let mut anclas = cierres.clone();
    anclas.push(ultimo_cierre + Duration::days(cfg.year_days));

    let ancla: Vec<Vec<Option<usize>>> = anclas
        .iter()
        .map(|e| {
            (0..pos.len())
                .map(|p| {
                    let objetivo = *e - Duration::days(pos[p].days_before);
                    let mut mejor: Option<(i64, usize)> = None;
                    for (k, f) in filas.iter().enumerate() {
                        if f.tipo != pos[p].period {
                            continue;
                        }
                        let d = dias(f.fin, objetivo).abs();
                        if d <= cfg.tolerance_days && mejor.is_none_or(|(md, _)| d < md) {
                            mejor = Some((d, k));
                        }
                    }
                    mejor.map(|(_, k)| k)
                })
                .collect()
        })
        .collect();

    // Año fiscal inmediatamente anterior, solo si es contiguo.
    let previa = |i: usize| -> Option<usize> {
        let j = i.checked_sub(1)?;
        ((dias(anclas[i], anclas[j]) - cfg.year_days).abs() <= cfg.tolerance_days).then_some(j)
    };
    let ytd = |i: usize, p: usize, c: usize| -> f64 { ancla[i][p].map_or(NAN, |k| filas[k].v[c]) };
    // Q2 y Q3 usan el dato trimestral reportado si existe; si no, la diferencia de acumulados. Así una reexpresión entre informes no
    // distorsiona los estados de resultados.
    let trim = |i: usize, p: usize, c: usize| -> f64 {
        if p == 0 {
            return ytd(i, p, c);
        }
        if p < ultimo {
            if let Some(k) = ancla[i][p] {
                if let Some(x) = filas.iter().find(|x| x.tipo == pos[0].period && x.fin == filas[k].fin) {
                    if !es_nan(x.v[c]) {
                        return x.v[c];
                    }
                }
            }
        }
        ytd(i, p, c) - ytd(i, p - 1, c)
    };
    let ttm = |i: usize, p: usize, c: usize| -> f64 {
        if p == ultimo {
            return ytd(i, p, c);
        }
        match previa(i) {
            None => NAN,
            Some(j) => ytd(j, ultimo, c) - ytd(j, p, c) + ytd(i, p, c),
        }
    };

    let c_ing = m("Revenue");
    let (c_int, c_no_int) = (opt("NetInterestIncome"), opt("NoninterestIncome"));
    let alternativa = |f: &dyn Fn(usize) -> f64| -> f64 {
        let x = f(c_ing);
        if !es_nan(x) {
            return x;
        }
        match (c_int, c_no_int) {
            (Some(a), Some(b)) => f(a) + f(b),
            _ => NAN,
        }
    };
    let ing_trim = |i: usize, p: usize| alternativa(&|c| trim(i, p, c));
    let ing_ttm = |i: usize, p: usize| alternativa(&|c| ttm(i, p, c));

    let mut salida = Vec::new();
    for i in 0..anclas.len() {
        for p in 0..pos.len() {
            let Some(kf) = ancla[i][p] else { continue };
            let f = &filas[kf];
            let mut v = Valores::default();
            let j = previa(i);

            let ingresos_q = ing_trim(i, p);
            let utilidad_op_q = trim(i, p, m("OperatingIncome"));
            let utilidad_q = trim(i, p, m("NetIncome"));
            let flujo_q = trim(i, p, m("OperatingCashFlow"));
            v.poner("Revenue_Q", ingresos_q);
            v.poner("GrossProfit_Q", trim(i, p, m("GrossProfit")));
            v.poner("OperatingIncome_Q", utilidad_op_q);
            v.poner("NetIncome_Q", utilidad_q);
            v.poner("OperatingCashFlow_Q", flujo_q);
            v.poner("FCF_Q", flujo_q - trim(i, p, m("CapEx")));

            let ingresos = ing_ttm(i, p);
            let bruta = ttm(i, p, m("GrossProfit"));
            let utilidad_op = ttm(i, p, m("OperatingIncome"));
            let ebitda = utilidad_op + ttm(i, p, m("DepreciationAmortization"));
            let utilidad = ttm(i, p, m("NetIncome"));
            let flujo = ttm(i, p, m("OperatingCashFlow"));
            let capex = ttm(i, p, m("CapEx"));
            let fcf = flujo - capex;
            v.poner("Revenue_TTM", ingresos);
            v.poner("GrossProfit_TTM", bruta);
            v.poner("OperatingIncome_TTM", utilidad_op);
            v.poner("EBITDA_TTM", ebitda);
            v.poner("NetIncome_TTM", utilidad);
            v.poner("OperatingCashFlow_TTM", flujo);
            v.poner("CapEx_TTM", capex);
            v.poner("FCF_TTM", fcf);
            v.poner("DividendsPaid_TTM", ttm(i, p, m("DividendsPaid")));
            v.poner("ShareRepurchases_TTM", ttm(i, p, m("ShareRepurchases")));

            let activos = f.v[m("TotalAssets")];
            let patrimonio = f.v[m("StockholdersEquity")];
            let saldo = |nombre: &str| col.get(nombre).map_or(NAN, |c| f.v[*c]);
            // Deuda total: largo plazo y porción corriente sin contarla dos veces (el concepto «total» ya la incluye) más los
            // arrendamientos financieros.
            let (largo, corriente) = (saldo("LongTermDebtNoncurrent"), saldo("DebtCurrent"));
            let largo_plazo = if !es_nan(largo) && !es_nan(corriente) { largo + corriente } else { primero(&[saldo("LongTermDebtTotal"), largo, corriente]) };
            let arrendamiento = saldo("FinanceLeaseLiability");
            let deuda = if !es_nan(largo_plazo) || !es_nan(arrendamiento) { zero_si_nan(largo_plazo) + zero_si_nan(arrendamiento) } else { NAN };
            let efectivo = f.v[m("Cash")];
            let deuda_neta = deuda - efectivo;
            v.poner("TotalDebt", deuda);
            v.poner("NetDebt", deuda_neta);
            v.poner("GrossMargin", ratio(bruta, ingresos));
            v.poner("OperatingMargin", ratio(utilidad_op, ingresos));
            v.poner("EBITDAMargin", ratio(ebitda, ingresos));
            v.poner("NetMargin", ratio(utilidad, ingresos));
            v.poner("FCFMargin", ratio(fcf, ingresos));
            v.poner("PretaxMargin", ratio(ttm(i, p, m("PretaxIncome")), ingresos));
            v.poner("ROE", ratio(utilidad, patrimonio));
            v.poner("ROA", ratio(utilidad, activos));
            v.poner("AssetTurnover", ratio(ingresos, activos));
            v.poner("CurrentRatio", ratio(f.v[m("CurrentAssets")], f.v[m("CurrentLiabilities")]));
            v.poner("DebtToEquity", ratio(deuda, patrimonio));
            v.poner("LiabilitiesToAssets", ratio(f.v[m("TotalLiabilities")], activos));
            v.poner("EquityToAssets", ratio(patrimonio, activos));
            v.poner("NetDebtToEBITDA", ratio(deuda_neta, ebitda));
            v.poner("InterestCoverage", ratio(utilidad_op, ttm(i, p, m("InterestExpense"))));
            v.poner("EffectiveTaxRate", ratio(ttm(i, p, m("IncomeTax")), ttm(i, p, m("PretaxIncome"))));
            if let Some(j) = j {
                v.poner("Revenue_YoY", variacion(ingresos_q, ing_trim(j, p)));
                v.poner("OperatingIncome_YoY", variacion(utilidad_op_q, trim(j, p, m("OperatingIncome"))));
                v.poner("NetIncome_YoY", variacion(utilidad_q, trim(j, p, m("NetIncome"))));
            }
            salida.push(PeriodoFiscal { fin: f.fin, nombre: format!("Q{}", p + 1), v });
        }
    }
    salida
}

// ---- valoración -------------------------------------------------------------------------------------------------------------

/// Factor acumulado de todos los splits posteriores a `desde`. No hay límite superior: Yahoo ajusta los precios por todos sus splits,
/// incluso uno posterior a la última barra con precio (ocurre cuando faltan los precios tras el split).
pub fn factor_splits(splits: &[Split], desde: NaiveDate) -> f64 {
    splits.iter().filter(|s| s.fecha > desde).map(|s| s.ratio).product()
}

// Verificación de acciones (SharesCheck).
pub const ACCIONES_OK: &str = "ok";
pub const ACCIONES_SIN_VERIFICAR: &str = "sin_verificar";
pub const ACCIONES_INCONSISTENTE: &str = "inconsistente";
pub const ACCIONES_DILUIDO: &str = "promedio_diluido";
pub const ACCIONES_SIN_ACCIONES: &str = "sin_acciones";

pub struct AccionesPortada {
    pub cruda: f64,
    pub ajustada: f64,
    /// NaN si no hay.
    pub balance: f64,
}

/// Elige la fuente del total de acciones, en la base actual de splits. La portada manda si algún otro dato la respalda: el balance (sin
/// ajustar, de la misma presentación) o el promedio diluido. El balance a veces cuenta las acciones emitidas y no las en circulación,
/// así que el promedio diluido es un segundo testigo independiente. Sin portada se usa el promedio diluido, marcado como tal. El
/// resultado es NaN cuando no hay acciones confiables.
pub fn decidir_acciones(p: Option<&AccionesPortada>, diluidas: f64, tolerancia: f64) -> (&'static str, f64) {
    let cercanas = |a: f64, b: f64| (a / b - 1.0).abs() <= tolerancia;
    // Algunas empresas informan el promedio diluido en miles o millones de acciones aunque la unidad diga «shares»; para verificar la
    // portada también se acepta el dato reescalado (nunca se usa así como fuente única).
    let coincide_diluidas = |a: f64, d: f64| [1.0, 1e3, 1e6].iter().any(|k| cercanas(a, d * k));
    if let Some(p) = p {
        let (con_balance, con_diluidas) = (!es_nan(p.balance), !es_nan(diluidas));
        let ok_balance = con_balance && cercanas(p.cruda, p.balance);
        let ok_diluidas = con_diluidas && coincide_diluidas(p.ajustada, diluidas);
        return if ok_balance || ok_diluidas {
            (ACCIONES_OK, p.ajustada)
        } else if !con_balance && !con_diluidas {
            (ACCIONES_SIN_VERIFICAR, p.ajustada)
        } else {
            (ACCIONES_INCONSISTENTE, NAN)
        };
    }
    if !es_nan(diluidas) {
        return (ACCIONES_DILUIDO, diluidas);
    }
    (ACCIONES_SIN_ACCIONES, NAN)
}

/// Suma los valores distintos (uno por clase de acción) y descarta repeticiones.
fn suma_distinta(valores: &[f64]) -> f64 {
    let mut v = valores.to_vec();
    v.sort_by(f64::total_cmp);
    v.iter().enumerate().filter(|(i, x)| *i == 0 || **x != v[i - 1]).map(|(_, x)| x).sum()
}

/// Acciones de la portada del informe más reciente, su fecha de presentación y las del balance de la misma presentación (NaN si no hay).
fn acciones_recientes(portadas: &[Portada], balances: &HashMap<(String, String), Vec<ValorFecha>>, simbolo: &str) -> Option<(f64, NaiveDate, f64)> {
    let mut mejor = portadas.first()?;
    for p in &portadas[1..] {
        if !menor_portada(p, mejor) {
            mejor = p;
        }
    }
    let vs: Vec<f64> = portadas.iter().filter(|c| c.fin == mejor.fin && c.accession == mejor.accession).map(|c| c.valor).collect();
    let balance = match balances.get(&(simbolo.to_string(), mejor.accession.clone())).filter(|b| !b.is_empty()) {
        None => NAN,
        Some(b) => {
            let fin = b.iter().map(|x| x.fin).max().expect("no vacío");
            suma_distinta(&b.iter().filter(|x| x.fin == fin).map(|x| x.valor).collect::<Vec<_>>())
        }
    };
    Some((suma_distinta(&vs), mejor.presentado, balance))
}

/// Patrimonio de la primera fila de fundamentales con esa fecha de cierre que lo informe (cualquier tipo de período).
fn patrimonio_en(col: &Columnas, filas: &[FilaF], fin: NaiveDate) -> f64 {
    let c = col["StockholdersEquity"];
    filas.iter().find(|f| f.fin == fin && !es_nan(f.v[c])).map_or(NAN, |f| f.v[c])
}

#[derive(Debug, Clone)]
pub struct CampoVal {
    pub nombre: String,
    pub x: f64,
    pub fmt: Formato,
}

#[derive(Debug, Clone)]
pub struct Valoracion {
    /// Symbol, PriceDate, PeriodEnd, SharesCheck.
    pub cabecera: [String; 4],
    pub campos: Vec<CampoVal>,
}

/// Lecturas que comparten todos los símbolos.
pub struct EntradasValoracion {
    pub col: Columnas,
    pub precios: HashMap<String, PreciosSimbolo>,
    pub splits: HashMap<String, Vec<Split>>,
    pub acc: Acciones,
}

/// Retornos por horizonte (con AdjClose), volatilidad de 1 año, caída máxima y rango de 52 semanas (con Close).
fn estadisticas_precio(cfg: &Indicators, s: &PreciosSimbolo) -> Vec<CampoVal> {
    let n = s.fechas.len();
    let ultima = s.fechas[n - 1];
    let mut campos = Vec::new();
    for h in &cfg.horizons_months {
        let objetivo = dateutil::add_months(ultima, -(*h as i32));
        let k = s.fechas.partition_point(|d| *d <= objetivo);
        // Si la historia empieza unos días después del objetivo se usa el primer dato.
        let i = if k > 0 {
            Some(k - 1)
        } else if dias(s.fechas[0], objetivo) <= cfg.tolerance_days {
            Some(0)
        } else {
            None
        };
        let x = i.map_or(NAN, |i| s.adj[n - 1] / s.adj[i] - 1.0);
        campos.push(CampoVal { nombre: format!("Return_{h}M"), x, fmt: Ratio });
    }
    let ventana = cfg.trading_days_year as usize;
    let mut vol = NAN;
    if n > ventana {
        let r: Vec<f64> = (n - ventana..n).map(|i| (s.adj[i] / s.adj[i - 1]).ln()).collect();
        let media = r.iter().sum::<f64>() / r.len() as f64;
        let v = r.iter().map(|x| (x - media) * (x - media)).sum::<f64>() / (r.len() - 1) as f64;
        vol = v.sqrt() * (ventana as f64).sqrt();
    }
    let (mut maximo, mut caida) = (-f64::MAX, 0.0f64);
    for x in &s.adj {
        maximo = maximo.max(*x);
        caida = caida.min(x / maximo - 1.0);
    }
    let anio = &s.close[n.saturating_sub(ventana)..];
    let (alto, bajo) = anio.iter().fold((-f64::MAX, f64::MAX), |(a, b), x| (a.max(*x), b.min(*x)));
    let ultimo_close = s.close[n - 1];
    campos.extend([
        CampoVal { nombre: "Volatility_1Y".into(), x: vol, fmt: Ratio },
        CampoVal { nombre: "MaxDrawdown".into(), x: caida, fmt: Ratio },
        CampoVal { nombre: "High52w".into(), x: alto, fmt: Ratio },
        CampoVal { nombre: "Low52w".into(), x: bajo, fmt: Ratio },
        CampoVal { nombre: "PctFromHigh52w".into(), x: ultimo_close / alto - 1.0, fmt: Ratio },
        CampoVal { nombre: "PctFromLow52w".into(), x: ultimo_close / bajo - 1.0, fmt: Ratio },
    ]);
    campos
}

/// Valora un símbolo con el último período disponible y el precio más reciente; `None` si no tiene precios.
pub fn valorar(cfg: &Indicators, e: &EntradasValoracion, simbolo: &str, filas: &[FilaF], ultimo: &PeriodoFiscal) -> Option<Valoracion> {
    let serie = e.precios.get(simbolo).filter(|s| !s.fechas.is_empty())?;
    let n = serie.fechas.len();
    let (fecha_precio, precio) = (serie.fechas[n - 1], serie.close[n - 1]);
    let splits = e.splits.get(simbolo).map_or(&[][..], Vec::as_slice);

    // El precio está ajustado por splits; las acciones, a la fecha de su informe: se llevan a la base actual.
    let port = e.acc.portadas.get(simbolo).and_then(|p| acciones_recientes(p, &e.acc.balances, simbolo)).map(|(cobertura, presentado, balance)| AccionesPortada {
        cruda: cobertura,
        ajustada: cobertura * factor_splits(splits, presentado),
        balance,
    });
    let diluidas = e.acc.diluidas.get(simbolo).map_or(NAN, |d| d.valor * factor_splits(splits, d.presentado));
    let (mut bandera, mut acciones) = decidir_acciones(port.as_ref(), diluidas, cfg.shares_tolerance);
    let g = |k: &str| ultimo.v.get(k);
    // Sin portada se usa el promedio diluido, que no es un dato verificado: se exige un P/S verosímil.
    if bandera == ACCIONES_DILUIDO {
        let ingresos = g("Revenue_TTM");
        if ingresos > 0.0 {
            let ps = acciones * precio / ingresos;
            if ps < cfg.ps_min || ps > cfg.ps_max {
                (bandera, acciones) = (ACCIONES_INCONSISTENTE, NAN);
            }
        }
    }
    let cap = acciones * precio;
    let ev = cap + g("NetDebt");
    let c = |nombre: &str, x: f64, fmt: Formato| CampoVal { nombre: nombre.into(), x, fmt };
    let mut campos = vec![
        c("Price", precio, Ratio),
        c("Shares", acciones, Monto),
        c("MarketCap", cap, Monto),
        c("PE", ratio(cap, g("NetIncome_TTM")), Ratio),
        c("PS", ratio(cap, g("Revenue_TTM")), Ratio),
        c("PB", ratio(cap, patrimonio_en(&e.col, filas, ultimo.fin)), Ratio),
        c("EV", ev, Monto),
        c("EV_EBITDA", ratio(ev, g("EBITDA_TTM")), Ratio),
        c("FCFYield", ratio(g("FCF_TTM"), cap), Ratio),
        c("DividendYield", ratio(g("DividendsPaid_TTM"), cap), Ratio),
        c("BuybackYield", ratio(g("ShareRepurchases_TTM"), cap), Ratio),
    ];
    campos.extend(estadisticas_precio(cfg, serie));
    Some(Valoracion { cabecera: [simbolo.to_string(), fecha_precio.format(FECHA).to_string(), ultimo.fin.format(FECHA).to_string(), bandera.to_string()], campos })
}

// ---- etapa ------------------------------------------------------------------------------------------------------------------

/// Corre la etapa y escribe sp500_indicadores.csv y sp500_valoracion.csv.
pub fn indicadores(cfg: &Config, o: &Opciones) -> Result<Informe> {
    let inicio = Instant::now();
    let ind = &cfg.panel.indicators;
    log::info!("Panel: indicadores: lectura de los archivos de entrada");
    let entrada = |e: anyhow::Error| errs::PAN_FALTA_ENTRADA.error(e.to_string());
    let (col, grupos) = leer_fundamentales(&o.ruta(cfg, FILE_FUNDAMENTALES)).map_err(entrada)?;
    let trimestre = cfg
        .panel
        .fundamentals
        .periods
        .iter()
        .find(|p| p.name == ind.positions[0].period)
        .ok_or_else(|| anyhow!("el primer período de [panel.indicators] positions no existe en [panel.fundamentals] periods"))?;
    let acc = leer_acciones(&o.ruta(cfg, FILE_ACCIONES), trimestre).map_err(entrada)?;
    let precios = leer_precios(&o.ruta(cfg, FILE_PRECIOS)).map_err(entrada)?;
    let splits = leer_splits(&o.ruta(cfg, FILE_SPLITS)).map_err(entrada)?;
    let e = EntradasValoracion { col: col.clone(), precios, splits, acc };
    log::info!("Panel: indicadores: {} símbolos con fundamentales", grupos.len());

    let (mut valoraciones, mut omitidos, mut sin_cap): (Vec<Valoracion>, Vec<String>, Vec<Vec<String>>) = (vec![], vec![], vec![]);
    let mut n_periodos = 0;
    let (ruta_ind, ruta_val) = (o.ruta(cfg, FILE_INDICADORES), o.ruta(cfg, FILE_VALORACION));
    escribir_csv(&ruta_ind, |w| {
        let mut cab = vec!["Symbol".to_string(), "PeriodEnd".into(), "FiscalPeriod".into()];
        cab.extend(COLUMNAS_INDICADORES.iter().map(|(n, _)| n.to_string()));
        w.write_record(&cab)?;
        for g in &grupos {
            let calculados = calcular_periodos(ind, &col, &g.filas);
            for p in &calculados {
                let mut fila = vec![g.simbolo.clone(), p.fin.format(FECHA).to_string(), p.nombre.clone()];
                fila.extend(COLUMNAS_INDICADORES.iter().map(|(n, f)| formatear(p.v.get(n), *f, ind.decimals as usize)));
                w.write_record(&fila)?;
            }
            n_periodos += calculados.len();
            log::debug!("Panel: indicadores: {}: {} períodos", g.simbolo, calculados.len());
            let v = calculados.last().and_then(|u| valorar(ind, &e, &g.simbolo, &g.filas, u));
            let Some(v) = v else {
                log::debug!("Panel: indicadores: {}: omitido de la valoración (sin año fiscal completo o sin precios)", g.simbolo);
                omitidos.push(g.simbolo.clone());
                continue;
            };
            // Solo se avisa lo que deja la capitalización vacía; «sin_verificar» es informativo.
            let b = v.cabecera[3].as_str();
            if b == ACCIONES_INCONSISTENTE || b == ACCIONES_SIN_ACCIONES {
                sin_cap.push(vec![g.simbolo.clone(), b.to_string()]);
            } else {
                log::debug!("Panel: indicadores: {}: verificación de acciones {b}", g.simbolo);
            }
            valoraciones.push(v);
        }
        Ok(())
    })?;
    if valoraciones.is_empty() {
        bail!("sin datos para la valoración");
    }
    let mut verificacion: BTreeMap<String, usize> = BTreeMap::new();
    escribir_csv(&ruta_val, |w| {
        let mut cab: Vec<String> = ["Symbol", "PriceDate", "PeriodEnd", "SharesCheck"].map(String::from).to_vec();
        cab.extend(valoraciones[0].campos.iter().map(|c| c.nombre.clone()));
        w.write_record(&cab)?;
        for v in &valoraciones {
            let mut fila = v.cabecera.to_vec();
            fila.extend(v.campos.iter().map(|c| formatear(c.x, c.fmt, ind.decimals as usize)));
            w.write_record(&fila)?;
            *verificacion.entry(v.cabecera[3].clone()).or_default() += 1;
        }
        Ok(())
    })?;

    let resumen = verificacion.iter().map(|(k, n)| format!("{k} {n}")).collect::<Vec<_>>().join(" · ");
    log::info!("Panel: indicadores: {} períodos en {}, {} valoraciones en {}", miles(n_periodos), ruta_ind.display(), valoraciones.len(), ruta_val.display());
    log::info!("Panel: indicadores: verificación de acciones: {resumen}");
    logx::warn_table(&["Símbolo", "Verificación de acciones"], &sin_cap, &errs::PAN_DATO.msg(format!("{} empresas sin capitalización por la verificación de acciones", sin_cap.len())));
    if !omitidos.is_empty() {
        log::warn!("{}", errs::PAN_DATO.msg(format!("{} omitidos de la valoración (sin año fiscal completo o sin precios): {}", omitidos.len(), omitidos.join(", "))));
    }
    Ok(Informe {
        etapa: "indicadores".into(),
        procesados: valoraciones.len(),
        duracion: inicio.elapsed(),
        detalle: vec![
            format!("{} períodos → {}", miles(n_periodos), ruta_ind.display()),
            format!("{} valoraciones → {}", miles(valoraciones.len()), ruta_val.display()),
            format!("verificación de acciones: {resumen}"),
        ],
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(s: &str) -> NaiveDate {
        dateutil::must_parse(s)
    }

    #[test]
    fn ratios_need_positive_denominators() {
        assert_eq!(ratio(10.0, 4.0), 2.5);
        assert!(ratio(10.0, 0.0).is_nan() && ratio(10.0, -1.0).is_nan() && ratio(NAN, 1.0).is_nan());
        assert_eq!(variacion(12.0, 10.0), 0.19999999999999996);
        assert!(variacion(12.0, 0.0).is_nan());
        assert_eq!(primero(&[NAN, 3.0, 4.0]), 3.0);
    }

    #[test]
    fn formatting_follows_the_column_kind() {
        assert_eq!(formatear(1234.5678, Formato::Monto, 4), "1235");
        assert_eq!(formatear(0.123456, Formato::Ratio, 4), "0.1235");
        assert_eq!(formatear(NAN, Formato::Ratio, 4), "");
        assert_eq!(COLUMNAS_INDICADORES.len(), 37);
    }

    #[test]
    fn fiscal_closes_keep_the_usual_date_and_drop_rolling_ones() {
        let fechas = vec![f("2021-12-31"), f("2022-12-31"), f("2023-12-30"), f("2023-06-30"), f("2022-12-31")];
        let c = cierres_fiscales(fechas, 15);
        assert_eq!(c, [f("2021-12-31"), f("2022-12-31"), f("2023-12-30")]);
        assert!(cierres_fiscales(vec![], 15).is_empty());
    }

    #[test]
    fn split_factor_counts_only_later_splits() {
        let s = [Split { fecha: f("2024-06-10"), ratio: 4.0 }, Split { fecha: f("2020-01-01"), ratio: 2.0 }];
        assert_eq!(factor_splits(&s, f("2023-01-01")), 4.0);
        assert_eq!(factor_splits(&s, f("2019-01-01")), 8.0);
        assert_eq!(factor_splits(&s, f("2025-01-01")), 1.0);
    }

    #[test]
    fn share_count_needs_a_witness_or_is_flagged() {
        let p = |cruda: f64, balance: f64| AccionesPortada { cruda, ajustada: cruda, balance };
        assert_eq!(decidir_acciones(Some(&p(100.0, 101.0)), NAN, 0.1), (ACCIONES_OK, 100.0));
        assert_eq!(decidir_acciones(Some(&p(100.0, NAN)), 100.0, 0.1), (ACCIONES_OK, 100.0));
        // Un promedio diluido informado en miles también respalda la portada.
        assert_eq!(decidir_acciones(Some(&p(100.0, NAN)), 0.1, 0.1).0, ACCIONES_OK);
        assert_eq!(decidir_acciones(Some(&p(100.0, NAN)), 100_000.0, 0.1).0, ACCIONES_INCONSISTENTE);
        assert_eq!(decidir_acciones(Some(&p(100.0, NAN)), NAN, 0.1), (ACCIONES_SIN_VERIFICAR, 100.0));
        assert_eq!(decidir_acciones(Some(&p(100.0, 300.0)), 500.0, 0.1).0, ACCIONES_INCONSISTENTE);
        assert_eq!(decidir_acciones(None, 50.0, 0.1), (ACCIONES_DILUIDO, 50.0));
        assert_eq!(decidir_acciones(None, NAN, 0.1).0, ACCIONES_SIN_ACCIONES);
        assert_eq!(suma_distinta(&[10.0, 10.0, 5.0]), 15.0);
    }
}
