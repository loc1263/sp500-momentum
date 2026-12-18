// Catálogo de códigos de error y aviso (TOP-<ÁREA>-<NNN>): cada mensaje del log y de los errores lleva su ID. Los IDs no se
// reutilizan ni se renumeran.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Code {
    pub id: &'static str,
    pub level: &'static str,
    pub title: &'static str,
    pub action: &'static str,
}

impl Code {
    pub fn msg(&self, text: impl AsRef<str>) -> String {
        format!("{}: {}", self.id, text.as_ref())
    }

    pub fn error(&self, text: impl AsRef<str>) -> anyhow::Error {
        anyhow::anyhow!("{}: {}", self.id, text.as_ref())
    }
}

macro_rules! codes {
    ($($name:ident = ($id:literal, $level:literal, $title:literal, $action:literal);)*) => {
        $(pub const $name: Code = Code { id: $id, level: $level, title: $title, action: $action };)*
        pub const CATALOG: &[Code] = &[$($name),*];
    };
}

codes! {
    CFG_MISSING = ("TOP-CFG-001", "warning", "No existe el archivo de configuración",
        "Se usan los valores por defecto. Crea config.toml o pasa --config con la ruta correcta.");
    CFG_BAD_DATES = ("TOP-CFG-002", "error", "start_date no es anterior a end_date",
        "Corrige [backtest] start_date / end_date o backtest_years en config.toml.");
    CFG_SHORT_HISTORY = ("TOP-CFG-003", "warning", "El período del backtest empieza antes del histórico descargado",
        "Sube [data] history_years (debe superar el mayor período + 1 año).");
    CFG_UNKNOWN_KEY = ("TOP-CFG-004", "error", "Sección o clave desconocida en la configuración",
        "Casi siempre es un typo en config.toml: compáralo con backend/config.toml.");
    CFG_INVALID = ("TOP-CFG-005", "error", "Valor inválido en la configuración",
        "Corrige en config.toml las claves que indica el mensaje (por ejemplo batch_size o months en 0, o una fracción fuera de 0 a 1).");

    NET_COMPOSITION = ("TOP-NET-001", "error", "Falló la descarga de la composición del índice",
        "Revisa la conexión; se usa lo guardado en SQLite. Reintenta o usa --no-cache.");
    NET_FALLBACK = ("TOP-NET-002", "warning", "Se usa la composición guardada en SQLite",
        "Los datos pueden estar desactualizados; vuelve a correr cuando haya conexión.");
    NET_CURRENT_LIST = ("TOP-NET-003", "error", "Falló la descarga de la lista actual del S&P 500",
        "Se usa la guardada en SQLite (puede ser vieja). Revisa la conexión.");
    NET_WIKI_FORMAT = ("TOP-NET-004", "error", "No se encontró la tabla de cambios en Wikipedia",
        "Es probable que Wikipedia cambiara el formato de la página; hay que ajustar el lector.");
    NET_RATE_LIMIT = ("TOP-NET-005", "error", "Yahoo limitó las solicitudes (rate limit) y quedaron tickers sin datos",
        "Ya se reintentó con espera. Vuelve a correr más tarde; los tickers afectados no entran en el ranking.");
    NET_RATE_RETRY = ("TOP-NET-006", "warning", "Yahoo limitó las solicitudes; se reintenta tras una espera",
        "No requiere acción: si el reintento funciona no se pierde nada.");
    NET_YAHOO = ("TOP-NET-007", "warning", "Yahoo informó un error al descargar datos",
        "Revisa el mensaje original; los tickers afectados pueden quedar sin datos.");

    DAT_BAD_DATES = ("TOP-DAT-001", "warning", "Filas con fecha no interpretable en la tabla de cambios",
        "Se ignoran. Si son muchas, el formato de la fuente cambió.");
    DAT_NO_HISTORY = ("TOP-DAT-002", "warning", "Sin composición histórica para esa fecha",
        "Esa fecha queda sin constituyentes; revisa history_years y el CSV histórico.");
    DAT_NO_SHARES = ("TOP-DAT-003", "warning", "Sin dato de acciones en circulación para algunos tickers",
        "Su capitalización queda en n/d y no entran en un universo filtrado por capitalización.");
    DAT_NO_CURRENT = ("TOP-DAT-004", "error", "No hay lista actual del S&P 500",
        "No se descargó ni existe en SQLite. Corre con conexión a internet.");
    DAT_NO_OHLCV = ("TOP-DAT-006", "warning", "Sin precios de apertura, máximo, mínimo o volumen para algunos tickers",
        "Quedan fuera del score técnico y del ranking final; suele ser un límite de Yahoo o un ticker nuevo. Vuelve a correr más tarde.");
    DAT_NO_FUNDAMENTALS = ("TOP-DAT-005", "warning", "Sin datos financieros para algunos tickers",
        "Quedan fuera del score de salud y del ranking final; suele ser un límite de Yahoo o un ticker nuevo. Vuelve a correr más tarde.");
    DAT_DB_NEWER = ("TOP-DAT-007", "error", "La base SQLite es de una versión más nueva del programa",
        "Actualiza el código (git pull) o usa otra base en [data] db_path; no se modifica la base.");

    BKT_EMPTY = ("TOP-BKT-001", "error", "El backtest no generó ningún rebalanceo",
        "Revisa las fechas, el histórico descargado y que el universo no sea demasiado chico.");
    BKT_NO_CONSTITUENTS = ("TOP-BKT-002", "warning", "Sin constituyentes en la fecha de rebalanceo",
        "Se omite ese rebalanceo.");
    BKT_FEW_TICKERS = ("TOP-BKT-003", "warning", "Pocos tickers disponibles en la fecha de rebalanceo",
        "Se omiten esos rebalanceos (menos de 10 candidatos); se avisa una vez por universo y período con el rango de fechas. Frecuente en mega-cap con períodos largos.");
    BKT_SHORT_WINDOW = ("TOP-BKT-004", "warning", "Ventana de precios insuficiente para rankear",
        "Se omite ese rebalanceo.");
    BKT_NO_PRICES = ("TOP-BKT-005", "warning", "Sin precios para mantener la selección durante el período",
        "El retorno de ese período no se computa.");
    BKT_TERM_FAILED = ("TOP-BKT-006", "warning", "Un plazo/calendario de arranque no produjo resultado",
        "Se omite ese calendario; el resto continúa.");

    ACT_SHORT_WINDOW = ("TOP-ACT-001", "error", "No hay ruedas de precios suficientes",
        "Descarga más historia (--no-cache) o reduce el plazo en meses.");
    ACT_GAPS = ("TOP-ACT-002", "warning", "Tickers con huecos en la ventana quedan fuera del ranking",
        "Misma regla que el backtest. Revisa si Yahoo falló para esos tickers y reintenta.");

    ETF_NO_RISK_FREE = ("TOP-ETF-005", "warning", "La referencia libre de riesgo no está disponible",
        "El score se calcula sin restarla (los ETFs casi sin riesgo quedan arriba). Revisa [etfq] risk_free_ticker: debe ser un ETF de las gestoras y tener historia completa.");

    GES_NO_FAMILY = ("TOP-GES-001", "warning", "Una gestora no devolvió ETFs",
        "Yahoo falló o no conoce ese nombre. Revisa [etfq] families: name debe ser el fundFamily de Yahoo (p. ej. 'iShares'). Las demás gestoras siguen.");
    GES_NO_CATEGORY = ("TOP-GES-002", "warning", "ETFs sin categoría",
        "Yahoo no informó la categoría: esos ETFs se comparan entre sí como 'Sin categoría'. Se reintenta en la próxima corrida.");
    GES_EMPTY = ("TOP-GES-003", "error", "Ningún ETF de las gestoras se pudo rankear",
        "Revisa la conexión y [etfq] families; los ETFs nuevos entran cuando acumulan historia para el plazo más largo.");

    QNT_NO_SIGNAL = ("TOP-QNT-001", "error", "No hay acciones suficientes para el ranking del modelo por score",
        "Descarga más historia (--no-cache) o baja [quant] top_n; revisa también TOP-DAT-005.");

    EVA_NO_DATA = ("TOP-EVA-001", "warning", "Empresas sin datos fundamentales en Yahoo",
        "Quedan fuera del evaluador; se reintentan en la próxima corrida.");
    EVA_TOO_FEW = ("TOP-EVA-002", "error", "Se obtuvieron datos de muy pocas empresas",
        "No se guardó el resultado para no reemplazar el anterior con uno incompleto. Suele ser un límite de Yahoo: reintenta más tarde o baja [evaluator] min_coverage.");
    EVA_NO_LIST = ("TOP-EVA-003", "warning", "Una de las listas de empresas está vacía",
        "El evaluador sigue con las demás. Para el S&P 500, corre antes topwx quant o el pipeline completo (bajan la lista actual del índice); si no quieres ese universo, pon [evaluator] sp500 = false.");

    VIS_NO_REF = ("TOP-VIS-001", "error", "No se pudo bajar el historial de SPY",
        "SPY es la referencia de beta y de los rendimientos relativos. Revisa la conexión o reintenta más tarde (suele ser un límite de Yahoo).");
    VIS_NO_UNIVERSE = ("TOP-VIS-002", "error", "El screener de Yahoo no devolvió instrumentos",
        "Revisa la conexión y [visor] (cap_min_billions, etf_top, etf_aum_min_millions); reintenta más tarde.");
    VIS_NO_DATA = ("TOP-VIS-003", "warning", "Instrumentos sin historial en Yahoo",
        "Quedan fuera de la tabla; se reintentan en la próxima corrida.");
    VIS_TOO_FEW = ("TOP-VIS-004", "error", "Se obtuvieron datos de muy pocos instrumentos",
        "No se guardó el resultado para no reemplazar el anterior con uno incompleto. Suele ser un límite de Yahoo: reintenta más tarde o baja [visor] min_coverage.");

    DES_UNIVERSO = ("TOP-DES-001", "warning", "No se pudo calcular un universo del canal de desviación",
        "Se conserva el resultado anterior de ese universo y se sigue con los demás. Revisa la conexión o reintenta más tarde.");
    DES_SIN_DATOS = ("TOP-DES-002", "warning", "Instrumentos sin precios en Yahoo para el canal de desviación",
        "Quedan fuera del ranking; se reintentan en la próxima corrida.");
    DES_POCOS = ("TOP-DES-003", "error", "Se obtuvieron precios de muy pocos instrumentos del universo",
        "No se guardó el universo para no reemplazar el anterior con uno incompleto. Suele ser un límite de Yahoo: reintenta más tarde o baja [desviacion] min_coverage.");
    DES_TODOS = ("TOP-DES-004", "error", "No se pudo calcular ningún universo del canal de desviación",
        "Revisa la conexión y el log de la corrida; reintenta más tarde.");

    SEC_SIN_DATOS = ("TOP-SEC-001", "warning", "ETF sectoriales sin precios en Yahoo",
        "Quedan fuera de la señal y del seguimiento; se reintentan en la próxima corrida.");
    SEC_POCOS = ("TOP-SEC-002", "error", "Se obtuvieron precios de muy pocos ETF sectoriales",
        "No se guardó el resultado para no reemplazar el anterior con uno incompleto. Suele ser un límite de Yahoo: reintenta más tarde o baja [sector] min_coverage.");
    SEC_CALCULO = ("TOP-SEC-003", "error", "No se pudo calcular la señal o el seguimiento de sectores",
        "Faltan datos: la señal necesita [sector] lookback + 2 meses cerrados y el seguimiento 55 sesiones. Sube [sector] years o reintenta más tarde.");

    MOM_SIN_FACTORES = ("TOP-MOM-001", "error", "Sin precios de los ETF que arman los factores del momentum residual",
        "Se necesitan SPY, IWM, IWD, IWF y ^IRX. Suele ser un límite de Yahoo: reintenta más tarde.");
    MOM_HISTORIA_CORTA = ("TOP-MOM-002", "error", "Pocos meses de precios para la regresión del momentum residual",
        "La señal necesita [momentum] regression_months + 2 cierres de mes. Sube [momentum] years.");
    MOM_POCOS = ("TOP-MOM-003", "error", "Muy pocas acciones con señal de momentum",
        "No se guardó el resultado para no reemplazar el anterior con uno incompleto. Suele ser un límite de Yahoo: reintenta más tarde o baja [momentum] min_coverage.");
    MOM_SIN_SECTOR = ("TOP-MOM-004", "warning", "Acciones sin sector en la lista de empresas",
        "Entran al momentum como «Sin sector»: comparten un solo tope de sector.");

    PAN_SIN_CONTACTO = ("TOP-PAN-001", "error", "Falta el contacto para la SEC",
        "La SEC exige identificarse con «Nombre correo@dominio.com». Define la variable de entorno SEC_USER_AGENT (en GitHub, el secreto del mismo nombre) o [panel.sec] user_agent en config.local.toml.");
    PAN_SIN_DATOS = ("TOP-PAN-002", "warning", "Símbolos sin datos en el Panel SP500",
        "Quedan fuera del panel; se reintentan en la próxima corrida. El detalle de cada causa está en el log.");
    PAN_POCOS = ("TOP-PAN-003", "error", "Se superó el máximo de símbolos fallidos de una etapa del Panel SP500",
        "No se guardó la etapa para no reemplazar el resultado anterior con uno incompleto. Suele ser un límite de Yahoo o de la SEC: reintenta más tarde o sube [panel] max_failed.");
    PAN_FALTA_ENTRADA = ("TOP-PAN-004", "error", "Falta un archivo de una etapa anterior del Panel SP500",
        "Corre antes las etapas que lo generan: topwx panel precios sec (o sin etapas, para correr todas).");
    PAN_CARTERA = ("TOP-PAN-005", "warning", "No se pudo leer el 13F de un gestor",
        "Se omite ese trimestre o gestor; el resto de las carteras se publica igual.");
    PAN_DATO = ("TOP-PAN-006", "warning", "Dato del Panel SP500 a revisar",
        "No se alteró ni se rellenó: el campo queda vacío o el símbolo fuera del cálculo, y el motivo está en el log.");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn ids_are_unique_and_well_formed() {
        let re = regex::Regex::new(r"^TOP-[A-Z]{3}-\d{3}$").unwrap();
        let mut seen = HashSet::new();
        for c in CATALOG {
            assert!(re.is_match(c.id), "{}", c.id);
            assert!(seen.insert(c.id), "repetido: {}", c.id);
        }
    }

    #[test]
    fn msg_prefixes_id() {
        assert_eq!(NET_YAHOO.msg("x"), "TOP-NET-007: x");
        assert_eq!(CFG_INVALID.error("y").to_string(), "TOP-CFG-005: y");
    }
}
