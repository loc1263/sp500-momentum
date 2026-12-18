// Escribe una hoja de Excel (.xlsx) con formato de número y color de fondo por celda. Cubre lo que necesita el sitio: textos y números,
// encabezado fijo con filtros y los colores verde, amarillo y rojo.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::HashMap;
use std::io::Write;

use anyhow::Result;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::gojson;

/// Color de una celda: el de un nivel (Good, Warn, Bad) o el de un encabezado (Head, HeadGreen).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Tone {
    #[default]
    None,
    Good,
    Warn,
    Bad,
    Head,
    HeadGreen,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub enum Value {
    #[default]
    Blank,
    Text(String),
    Num(f64),
}

/// `format` es un código de número de Excel (`0.0"%"`); vacío para el general.
#[derive(Debug, Clone, Default)]
pub struct Cell {
    pub value: Value,
    pub format: String,
    pub tone: Tone,
}

impl Cell {
    pub fn text(s: impl Into<String>) -> Cell {
        Cell { value: Value::Text(s.into()), ..Default::default() }
    }
}

/// La primera fila es el encabezado: queda fija y con filtros. `freeze_cols` deja fijas las primeras columnas.
#[derive(Debug, Clone, Default)]
pub struct Sheet {
    pub name: String,
    pub widths: Vec<f64>,
    pub rows: Vec<Vec<Cell>>,
    pub freeze_cols: usize,
}

const XML_HEADER: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n";

/// Fondo y letra de cada tono (los mismos de «Bueno», «Neutro» e «Incorrecto» de Excel).
fn colors(t: Tone) -> (&'static str, &'static str) {
    match t {
        Tone::Good => ("FFC6EFCE", "FF006100"),
        Tone::Warn => ("FFFFEB9C", "FF9C5700"),
        Tone::Bad => ("FFFFC7CE", "FF9C0006"),
        Tone::Head => ("FFD9E1F2", "FF000000"),
        // Verde claro de Excel (Verde, Énfasis 6, claro 40 %): se distingue del verde de las celdas «Bien».
        Tone::HeadGreen => ("FFC6E0B4", "FF000000"),
        Tone::None => ("", ""),
    }
}

fn tone_pos(t: Tone) -> usize {
    match t {
        Tone::None => 0,
        Tone::Good => 1,
        Tone::Warn => 2,
        Tone::Bad => 3,
        Tone::Head => 4,
        Tone::HeadGreen => 5,
    }
}

const TONES: [Tone; 5] = [Tone::Good, Tone::Warn, Tone::Bad, Tone::Head, Tone::HeadGreen];

/// Reparte un índice de estilo (cellXfs) a cada combinación de formato de número y tono.
struct Styles {
    keys: Vec<(String, Tone)>,
    index: HashMap<(String, Tone), usize>,
    formats: HashMap<String, usize>,
    order: Vec<String>,
}

impl Styles {
    fn new() -> Styles {
        let mut s = Styles { keys: vec![], index: HashMap::new(), formats: HashMap::new(), order: vec![] };
        s.of("", Tone::None);
        s
    }

    fn of(&mut self, format: &str, tone: Tone) -> usize {
        let k = (format.to_string(), tone);
        if let Some(i) = self.index.get(&k) {
            return *i;
        }
        if !format.is_empty() && !self.formats.contains_key(format) {
            self.formats.insert(format.to_string(), 164 + self.order.len());
            self.order.push(format.to_string());
        }
        self.index.insert(k.clone(), self.keys.len());
        self.keys.push(k);
        self.keys.len() - 1
    }

    fn xml(&self) -> String {
        let mut b = String::from(XML_HEADER);
        b.push_str(r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#);
        if !self.order.is_empty() {
            b.push_str(&format!(r#"<numFmts count="{}">"#, self.order.len()));
            for f in &self.order {
                b.push_str(&format!(r#"<numFmt numFmtId="{}" formatCode="{}"/>"#, self.formats[f], escape(f)));
            }
            b.push_str("</numFmts>");
        }
        b.push_str(r#"<fonts count="6"><font><sz val="11"/><name val="Calibri"/></font>"#);
        for t in TONES {
            let bold = if matches!(t, Tone::Head | Tone::HeadGreen) { "<b/>" } else { "" };
            b.push_str(&format!(r#"<font>{bold}<sz val="11"/><color rgb="{}"/><name val="Calibri"/></font>"#, colors(t).1));
        }
        b.push_str(r#"</fonts><fills count="7"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill>"#);
        for t in TONES {
            b.push_str(&format!(r#"<fill><patternFill patternType="solid"><fgColor rgb="{}"/><bgColor indexed="64"/></patternFill></fill>"#, colors(t).0));
        }
        b.push_str(r#"</fills><borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders>"#);
        b.push_str(r#"<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>"#);
        b.push_str(&format!(r#"<cellXfs count="{}">"#, self.keys.len()));
        for (format, tone) in &self.keys {
            let num_fmt = self.formats.get(format).copied().unwrap_or(0);
            let pos = tone_pos(*tone);
            let fill = if pos > 0 { pos + 1 } else { 0 };
            b.push_str(&format!(r#"<xf numFmtId="{num_fmt}" fontId="{pos}" fillId="{fill}" borderId="0" xfId="0" applyNumberFormat="1" applyFont="1" applyFill="1""#));
            if matches!(tone, Tone::Head | Tone::HeadGreen) {
                b.push_str(r#" applyAlignment="1"><alignment vertical="top" wrapText="1"/></xf>"#);
            } else {
                b.push_str("/>");
            }
        }
        b.push_str(r#"</cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>"#);
        b
    }
}

/// Escapa texto XML como `xml.EscapeText` de Go (también las comillas, que en atributos hacen falta).
fn escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => o.push_str("&#34;"),
            '\'' => o.push_str("&#39;"),
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '\t' => o.push_str("&#x9;"),
            '\n' => o.push_str("&#xA;"),
            '\r' => o.push_str("&#xD;"),
            c => o.push(c),
        }
    }
    o
}

/// Letra de la columna de Excel (0 = A, 26 = AA).
fn column(i: usize) -> String {
    let mut s = Vec::new();
    let mut n = i + 1;
    while n > 0 {
        s.push(b'A' + ((n - 1) % 26) as u8);
        n = (n - 1) / 26;
    }
    s.reverse();
    String::from_utf8(s).expect("ascii")
}

fn sheet_xml(sh: &Sheet, st: &mut Styles) -> String {
    let mut b = String::from(XML_HEADER);
    b.push_str(r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#);
    let width = sh.rows.iter().map(Vec::len).max().unwrap_or(0);
    if width > 0 && !sh.rows.is_empty() {
        b.push_str(&format!(r#"<dimension ref="A1:{}{}"/>"#, column(width - 1), sh.rows.len()));
    }
    b.push_str(r#"<sheetViews><sheetView workbookViewId="0">"#);
    if sh.rows.len() > 1 {
        let top = format!("{}2", column(sh.freeze_cols));
        let (xs, pane) = if sh.freeze_cols > 0 { (format!(r#" xSplit="{}""#, sh.freeze_cols), "bottomRight") } else { (String::new(), "bottomLeft") };
        b.push_str(&format!(r#"<pane{xs} ySplit="1" topLeftCell="{top}" activePane="{pane}" state="frozen"/>"#));
    }
    b.push_str(r#"</sheetView></sheetViews><sheetFormatPr defaultRowHeight="15"/>"#);
    if !sh.widths.is_empty() {
        b.push_str("<cols>");
        for (i, w) in sh.widths.iter().enumerate() {
            b.push_str(&format!(r#"<col min="{0}" max="{0}" width="{1}" customWidth="1"/>"#, i + 1, gojson::fixed(*w)));
        }
        b.push_str("</cols>");
    }
    b.push_str("<sheetData>");
    for (ri, row) in sh.rows.iter().enumerate() {
        if ri == 0 {
            b.push_str(r#"<row r="1" ht="62" customHeight="1">"#);
        } else {
            b.push_str(&format!(r#"<row r="{}">"#, ri + 1));
        }
        for (ci, c) in row.iter().enumerate() {
            let r = format!("{}{}", column(ci), ri + 1);
            let s = st.of(&c.format, c.tone);
            match &c.value {
                Value::Num(v) => b.push_str(&format!(r#"<c r="{r}" s="{s}"><v>{}</v></c>"#, gojson::fixed(*v))),
                Value::Text(t) => b.push_str(&format!(r#"<c r="{r}" s="{s}" t="inlineStr"><is><t xml:space="preserve">{}</t></is></c>"#, escape(t))),
                Value::Blank if c.tone != Tone::None => b.push_str(&format!(r#"<c r="{r}" s="{s}"/>"#)),
                Value::Blank => {}
            }
        }
        b.push_str("</row>");
    }
    b.push_str("</sheetData>");
    if width > 0 && !sh.rows.is_empty() {
        b.push_str(&format!(r#"<autoFilter ref="A1:{}{}"/>"#, column(width - 1), sh.rows.len()));
    }
    b.push_str("</worksheet>");
    b
}

/// Arma el archivo .xlsx de la hoja.
pub fn write(sh: &Sheet) -> Result<Vec<u8>> {
    let name = if sh.name.is_empty() { "Hoja1" } else { &sh.name };
    let mut st = Styles::new();
    let sheet = sheet_xml(sh, &mut st); // primero la hoja: así los estilos usados quedan registrados
    let files: [(&str, String); 6] = [
        (
            "[Content_Types].xml",
            format!(
                "{XML_HEADER}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
<Default Extension=\"xml\" ContentType=\"application/xml\"/>\
<Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>\
<Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>\
<Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/></Types>"
            ),
        ),
        (
            "_rels/.rels",
            format!(
                "{XML_HEADER}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>"
            ),
        ),
        (
            "xl/workbook.xml",
            format!(
                "{XML_HEADER}<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" \
xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><sheets><sheet name=\"{}\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>",
                escape(name)
            ),
        ),
        (
            "xl/_rels/workbook.xml.rels",
            format!(
                "{XML_HEADER}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/>\
<Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/></Relationships>"
            ),
        ),
        ("xl/worksheets/sheet1.xml", sheet),
        ("xl/styles.xml", st.xml()),
    ];
    let mut zw = ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, body) in files {
        zw.start_file(name, opts)?;
        zw.write_all(body.as_bytes())?;
    }
    Ok(zw.finish()?.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn read(zip: &[u8], name: &str) -> String {
        let mut a = zip::ZipArchive::new(std::io::Cursor::new(zip)).unwrap();
        let mut s = String::new();
        a.by_name(name).unwrap().read_to_string(&mut s).unwrap();
        s
    }

    #[test]
    fn column_letters() {
        assert_eq!((column(0), column(25), column(26), column(701), column(702)), ("A".into(), "Z".into(), "AA".into(), "ZZ".into(), "AAA".into()));
    }

    #[test]
    fn sheet_has_header_styles_and_escaped_text() {
        let head = vec![Cell { value: Value::Text("a<b".into()), tone: Tone::Head, ..Default::default() }, Cell::text("n")];
        let row = vec![
            Cell { value: Value::Num(1234.5), format: "0.0\"%\"".into(), tone: Tone::Good },
            Cell { value: Value::Blank, tone: Tone::Bad, ..Default::default() },
            Cell::default(),
        ];
        let sh = Sheet { name: "Empresas".into(), widths: vec![9.0, 12.5], rows: vec![head, row], freeze_cols: 1 };
        let z = write(&sh).unwrap();
        let sheet = read(&z, "xl/worksheets/sheet1.xml");
        assert!(sheet.contains(r#"<dimension ref="A1:C2"/>"#) && sheet.contains(r#"<pane xSplit="1" ySplit="1" topLeftCell="B2""#));
        assert!(sheet.contains("a&lt;b") && sheet.contains("<v>1234.5</v>") && sheet.contains(r#"<c r="B2" s="3"/>"#) && !sheet.contains(r#"r="C2""#));
        assert!(sheet.contains(r#"<col min="2" max="2" width="12.5""#) && sheet.contains(r#"<autoFilter ref="A1:C2"/>"#));
        let styles = read(&z, "xl/styles.xml");
        assert!(styles.contains(r#"formatCode="0.0&#34;%&#34;""#) && styles.contains(r#"<cellXfs count="4">"#));
    }
}
