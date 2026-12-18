// Analizador de tablas HTML: extrae filas y celdas de una página (con colspan y rowspan).
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::HashMap;
use std::sync::OnceLock;

use regex::Regex;
use scraper::{ElementRef, Html, Node};

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub cells: Vec<String>,
    pub header: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Table {
    pub rows: Vec<Row>,
}

fn re(cell: &'static OnceLock<Regex>, pat: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pat).expect("regex"))
}

fn clean(raw: &str) -> String {
    static FOOT: OnceLock<Regex> = OnceLock::new();
    static SPACES: OnceLock<Regex> = OnceLock::new();
    let no_notes = re(&FOOT, r"\[[^\]]*\]").replace_all(raw, "");
    re(&SPACES, r"\s+").replace_all(&no_notes, " ").trim().to_string()
}

/// Tablas de nivel superior de la página (las anidadas quedan dentro de la celda que las contiene).
pub fn parse_tables(page: &str) -> Vec<Table> {
    let doc = Html::parse_document(page);
    let mut out = Vec::new();
    walk(doc.root_element(), &mut out);
    out
}

fn walk(el: ElementRef, out: &mut Vec<Table>) {
    for c in el.children().filter_map(ElementRef::wrap) {
        if c.value().name() == "table" {
            out.push(parse_table(c));
        } else {
            walk(c, out);
        }
    }
}

fn collect_rows<'a>(el: ElementRef<'a>, trs: &mut Vec<ElementRef<'a>>) {
    for c in el.children().filter_map(ElementRef::wrap) {
        match c.value().name() {
            "tr" => trs.push(c),
            "thead" | "tbody" | "tfoot" => collect_rows(c, trs),
            _ => {}
        }
    }
}

struct Span {
    left: usize,
    text: String,
}

fn parse_table(table: ElementRef) -> Table {
    let mut trs = Vec::new();
    collect_rows(table, &mut trs);
    let mut pending: HashMap<usize, Span> = HashMap::new();
    let mut out = Table::default();
    for tr in trs {
        let mut cells: Vec<String> = Vec::new();
        let (mut headers, mut total, mut col) = (0usize, 0usize, 0usize);
        let fill = |cells: &mut Vec<String>, col: &mut usize, pending: &mut HashMap<usize, Span>| {
            while let Some(p) = pending.get_mut(col) {
                if p.left == 0 {
                    break;
                }
                cells.push(p.text.clone());
                p.left -= 1;
                *col += 1;
            }
        };
        for c in tr.children().filter_map(ElementRef::wrap) {
            let name = c.value().name();
            if name != "td" && name != "th" {
                continue;
            }
            fill(&mut cells, &mut col, &mut pending);
            total += 1;
            if name == "th" {
                headers += 1;
            }
            let text = cell_text(c);
            let (colspan, rowspan) = (attr_int(c, "colspan"), attr_int(c, "rowspan"));
            for _ in 0..colspan {
                cells.push(text.clone());
                if rowspan > 1 {
                    pending.insert(col, Span { left: rowspan - 1, text: text.clone() });
                }
                col += 1;
            }
        }
        fill(&mut cells, &mut col, &mut pending);
        if total == 0 && cells.is_empty() {
            continue;
        }
        out.rows.push(Row { cells, header: total > 0 && headers == total });
    }
    out
}

fn attr_int(el: ElementRef, name: &str) -> usize {
    el.value().attr(name).and_then(|v| v.trim().parse::<usize>().ok()).filter(|v| *v > 0).unwrap_or(1)
}

fn cell_text(el: ElementRef) -> String {
    fn go(el: ElementRef, b: &mut String) {
        let name = el.value().name();
        if name == "style" || name == "script" {
            return;
        }
        if name == "br" {
            b.push(' ');
        }
        for n in el.children() {
            match n.value() {
                Node::Text(t) => b.push_str(t),
                Node::Element(_) => go(ElementRef::wrap(n).expect("elemento"), b),
                _ => {}
            }
        }
    }
    let mut b = String::new();
    go(el, &mut b);
    clean(&b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_headers_footnotes_and_spans() {
        let html = r#"<html><body><table>
          <thead><tr><th>Symbol</th><th>Name</th></tr></thead>
          <tbody>
            <tr><td>BRK.B</td><td>Berkshire<sup>[1]</sup> <br>Hathaway</td></tr>
            <tr><td rowspan="2">X</td><td>a</td></tr>
            <tr><td>b</td></tr>
          </tbody></table></body></html>"#;
        let t = &parse_tables(html)[0];
        assert!(t.rows[0].header);
        assert_eq!(t.rows[0].cells, ["Symbol", "Name"]);
        assert_eq!(t.rows[1].cells, ["BRK.B", "Berkshire Hathaway"]);
        assert_eq!(t.rows[2].cells, ["X", "a"]);
        assert_eq!(t.rows[3].cells, ["X", "b"]);
        assert!(!t.rows[1].header);
    }

    #[test]
    fn nested_tables_stay_inside_their_cell() {
        let html = "<table><tr><td><table><tr><td>in</td></tr></table></td></tr></table><table><tr><td>2</td></tr></table>";
        assert_eq!(parse_tables(html).len(), 2);
    }
}
