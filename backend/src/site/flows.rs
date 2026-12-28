// Gráficos de flujos de la ficha de empresa: de dónde viene y a dónde va cada dólar de ingresos (estado de resultados) y de caja
// operativa, un par de diagramas por ejercicio anual. Los diagramas son Sankey en SVG: distribución de columnas, cintas y etiquetas.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::{BTreeMap, HashMap};

use serde_json::{json, Value};

use super::evaluator::money;
use super::fmt::{es_num, esc};
use crate::evaluator::{Company, Statement};
use crate::jsonnum::fixed;

const W: f64 = 800.0;
const H: f64 = 400.0;
const LEFT: f64 = 140.0;
const RIGHT: f64 = 140.0;
const NODE_W: f64 = 14.0;
const GAP: f64 = 10.0;
/// Alto mínimo que se reserva a cada nodo para que quepan sus dos líneas de etiqueta.
const MIN_SLOT: f64 = 30.0;
const EPS: f64 = 1e-9;

const BLUE: &str = "var(--s1)";
const ORANGE: &str = "var(--s2)";
const TEAL: &str = "var(--s3)";
const AMBER: &str = "var(--s4)";
const PINK: &str = "var(--s5)";
const GREEN: &str = "var(--s6)";
const RED: &str = "var(--neg)";
const GREY: &str = "var(--muted)";

struct Node {
    label: String,
    color: &'static str,
    col: usize,
    /// Valor que se rotula.
    disp: f64,
    /// Alto del nodo: el mayor entre lo que entra y lo que sale.
    val: f64,
    x: f64,
    y: f64,
    h: f64,
    in_links: Vec<usize>,
    out_links: Vec<usize>,
}

struct Link {
    from: usize,
    to: usize,
    v: f64,
    y0: f64,
    y1: f64,
}

struct Sankey {
    nodes: Vec<Node>,
    links: Vec<Link>,
    by_id: HashMap<String, usize>,
    /// Valor que representa el 100% en las etiquetas.
    base: f64,
    title: String,
}

impl Sankey {
    fn new(title: String, base: f64) -> Sankey {
        Sankey { nodes: vec![], links: vec![], by_id: HashMap::new(), base, title }
    }

    fn node(&mut self, id: &str, label: &str, color: &'static str, col: usize, disp: f64) {
        self.by_id.insert(id.into(), self.nodes.len());
        self.nodes.push(Node { label: label.into(), color, col, disp, val: 0.0, x: 0.0, y: 0.0, h: 0.0, in_links: vec![], out_links: vec![] });
    }

    /// Une dos nodos; los flujos nulos o negativos se ignoran.
    fn link(&mut self, from: &str, to: &str, v: f64) {
        let (Some(&f), Some(&t)) = (self.by_id.get(from), self.by_id.get(to)) else { return };
        if v <= EPS {
            return;
        }
        let i = self.links.len();
        self.links.push(Link { from: f, to: t, v, y0: 0.0, y1: 0.0 });
        self.nodes[f].out_links.push(i);
        self.nodes[t].in_links.push(i);
    }

    fn sum(&self, ls: &[usize]) -> f64 {
        ls.iter().map(|&i| self.links[i].v).sum()
    }

    fn pct(&self, v: f64) -> String {
        if self.base <= 0.0 {
            return String::new();
        }
        let p = v / self.base * 100.0;
        if p < 0.5 {
            "<1%".into()
        } else {
            format!("{}%", es_num(p, 0))
        }
    }

    fn svg(&mut self) -> String {
        for i in 0..self.nodes.len() {
            let v = self.sum(&self.nodes[i].in_links).max(self.sum(&self.nodes[i].out_links));
            self.nodes[i].val = v;
        }
        let visible: Vec<usize> = (0..self.nodes.len()).filter(|&i| self.nodes[i].val > EPS).collect();
        if visible.is_empty() {
            return String::new();
        }
        let mut cols: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        let mut max_col = 0;
        for &i in &visible {
            cols.entry(self.nodes[i].col).or_default().push(i);
            max_col = max_col.max(self.nodes[i].col);
        }
        let col_height = |nodes: &[Node], k: f64, ns: &[usize]| GAP * (ns.len() as f64 - 1.0) + ns.iter().map(|&i| (nodes[i].val * k).max(MIN_SLOT)).sum::<f64>();
        let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
        for &i in &visible {
            hi = hi.max(H / self.nodes[i].val);
        }
        for _ in 0..60 {
            let k = (lo + hi) / 2.0;
            if cols.values().all(|ns| col_height(&self.nodes, k, ns) <= H) {
                lo = k;
            } else {
                hi = k;
            }
        }
        let k = lo;
        let step = (W - LEFT - RIGHT - NODE_W) / (max_col.max(1) as f64);
        for (c, ns) in &cols {
            let mut y = (H - col_height(&self.nodes, k, ns)) / 2.0;
            for &i in ns {
                let n = &mut self.nodes[i];
                let slot = (n.val * k).max(MIN_SLOT);
                n.h = (n.val * k).max(1.5);
                n.x = LEFT + *c as f64 * step;
                n.y = y + (slot - n.h) / 2.0;
                y += slot + GAP;
            }
        }
        for &i in &visible {
            let mut out = self.nodes[i].out_links.clone();
            out.sort_by(|&a, &b| self.nodes[self.links[a].to].y.total_cmp(&self.nodes[self.links[b].to].y));
            let mut inn = self.nodes[i].in_links.clone();
            inn.sort_by(|&a, &b| self.nodes[self.links[a].from].y.total_cmp(&self.nodes[self.links[b].from].y));
            let (mut o, mut n_in) = (self.nodes[i].y, self.nodes[i].y);
            for &l in &out {
                self.links[l].y0 = o;
                o += self.links[l].v * k;
            }
            for &l in &inn {
                self.links[l].y1 = n_in;
                n_in += self.links[l].v * k;
            }
            self.nodes[i].out_links = out;
            self.nodes[i].in_links = inn;
        }

        let mut b = format!(r#"<svg viewBox="0 0 {} {}" role="img" aria-label="{}">"#, fixed(W), fixed(H), esc(&self.title));
        for l in &self.links {
            let (from, to) = (&self.nodes[l.from], &self.nodes[l.to]);
            if from.val <= EPS || to.val <= EPS {
                continue;
            }
            let color = if from.col == 0 { from.color } else { to.color };
            let (x0, x1, t) = (from.x + NODE_W, to.x, l.v * k);
            let xm = (x0 + x1) / 2.0;
            b.push_str(&format!(
                r#"<path class="flow" style="fill:{color}" d="M{x0:.1},{:.1} C{xm:.1},{:.1} {xm:.1},{:.1} {x1:.1},{:.1} L{x1:.1},{:.1} C{xm:.1},{:.1} {xm:.1},{:.1} {x0:.1},{:.1} Z"/>"#,
                l.y0,
                l.y0,
                l.y1,
                l.y1,
                l.y1 + t,
                l.y1 + t,
                l.y0 + t,
                l.y0 + t
            ));
        }
        for &i in &visible {
            let n = &self.nodes[i];
            b.push_str(&format!(
                r#"<rect x="{:.1}" y="{:.1}" width="{}" height="{:.1}" style="fill:{}"><title>{}: {}</title></rect>"#,
                n.x,
                n.y,
                fixed(NODE_W),
                n.h,
                n.color,
                esc(&n.label),
                esc(&money(Some(n.disp), ""))
            ));
        }
        for &i in &visible {
            let n = &self.nodes[i];
            let (mut x, mut anchor, mut class) = (n.x + NODE_W + 6.0, "start", "lbl");
            if n.col == 0 {
                x = n.x - 6.0;
                anchor = "end";
            } else if n.col != max_col {
                class = "lbl mid";
            }
            let yc = n.y + n.h / 2.0;
            b.push_str(&format!(
                r#"<text class="{class}" x="{x:.1}" y="{:.1}" text-anchor="{anchor}"><tspan class="n">{}</tspan><tspan class="v" x="{x:.1}" dy="14">{} · {}</tspan></text>"#,
                yc - 2.0,
                esc(&n.label),
                esc(&money(Some(n.disp), "")),
                self.pct(n.disp)
            ));
        }
        b.push_str("</svg>");
        b
    }
}

fn val(p: Option<f64>) -> Option<f64> {
    p.filter(|v| !v.is_nan())
}

fn or0(p: Option<f64>) -> f64 {
    val(p).unwrap_or(0.0)
}

/// Diagrama del estado de resultados: ingresos, costo de ventas, utilidad bruta, gastos operativos, impuestos y utilidad neta. Devuelve
/// el SVG o, si el ejercicio no se puede dibujar, el motivo.
fn income_flow(s: &Statement, title: String) -> (String, String) {
    let (rev, gp, op, pretax, ni) = (val(s.revenue), val(s.gross_profit), val(s.operating_income), val(s.pretax_income), val(s.net_income));
    let no = |m: &str| (String::new(), m.to_string());
    let (Some(rev), Some(op), Some(pretax), Some(ni)) = (rev.filter(|r| *r > 0.0), op, pretax, ni) else {
        return if rev.is_some_and(|r| r > 0.0) && gp.is_none() {
            no("Sin costo de ventas: no aplica a bancos, aseguradoras y otras empresas que no lo informan.")
        } else {
            no("Faltan datos del estado de resultados de este ejercicio.")
        };
    };
    let Some(gp) = gp else { return no("Sin costo de ventas: no aplica a bancos, aseguradoras y otras empresas que no lo informan.") };
    if gp > rev {
        return no("La utilidad bruta informada supera a los ingresos: el diagrama no se puede dibujar.");
    }
    if gp <= 0.0 || op <= 0.0 || op > gp || pretax <= 0.0 || ni <= 0.0 {
        return no("Ese ejercicio terminó con pérdida (operativa, antes de impuestos o neta): el diagrama solo muestra utilidades.");
    }
    let opex = gp - op;
    let other = pretax - op;
    let tax = pretax - ni;
    let (mut sga, mut rnd) = (or0(s.sga), or0(s.rnd));
    let sum = sga + rnd;
    if sum > opex && sum > 0.0 {
        sga = sga * opex / sum;
        rnd = rnd * opex / sum;
    }
    let mut rest = opex - sga - rnd;
    if rest < rev * 0.01 && rest > 0.0 {
        if sga >= rnd {
            sga += rest;
        } else {
            rnd += rest;
        }
        rest = 0.0;
    }

    let mut g = Sankey::new(title, rev);
    g.node("rev", "Ingresos", BLUE, 0, rev);
    if other > 0.0 {
        g.node("other", "Otros ingresos", BLUE, 0, other);
    }
    g.node("gp", "Utilidad bruta", GREEN, 1, gp);
    g.node("opex", "Gastos operativos", ORANGE, 2, opex);
    g.node("op", "Utilidad operativa", GREEN, 2, op);
    g.node("pre", "Antes de impuestos", GREEN, 3, pretax);
    if tax < 0.0 {
        g.node("taxben", "Beneficio fiscal", TEAL, 3, -tax);
    }
    g.node("cogs", "Costo de ventas", RED, 4, rev - gp);
    g.node("sga", "SG&A", AMBER, 4, sga);
    g.node("rnd", "I+D", PINK, 4, rnd);
    g.node("rest", "Otros gastos", GREY, 4, rest);
    if other < 0.0 {
        g.node("oexp", "Otros egresos", GREY, 4, -other);
    }
    if tax > 0.0 {
        g.node("tax", "Impuestos", RED, 4, tax);
    }
    g.node("ni", "Utilidad neta", TEAL, 4, ni);

    g.link("rev", "gp", gp);
    g.link("rev", "cogs", rev - gp);
    g.link("gp", "opex", opex);
    g.link("gp", "op", op);
    g.link("opex", "sga", sga);
    g.link("opex", "rnd", rnd);
    g.link("opex", "rest", rest);
    g.link("op", "pre", op.min(pretax));
    g.link("other", "pre", other.max(0.0));
    g.link("op", "oexp", (-other).max(0.0));
    g.link("pre", "tax", tax.max(0.0));
    g.link("pre", "ni", pretax - tax.max(0.0));
    g.link("taxben", "ni", (-tax).max(0.0));
    (g.svg(), String::new())
}

/// Diagrama de caja: de la utilidad neta y los ajustes sin caja al flujo operativo, de ahí a CapEx y flujo libre, y del flujo libre a
/// recompras, dividendos, pago de deuda y caja retenida.
fn cash_flow(s: &Statement, title: String) -> (String, String) {
    let (Some(ocf), Some(ni)) = (val(s.ocf), val(s.net_income)) else {
        return (String::new(), "Faltan datos del flujo de caja de este ejercicio o el flujo operativo fue negativo.".into());
    };
    if ocf <= 0.0 {
        return (String::new(), "Faltan datos del flujo de caja de este ejercicio o el flujo operativo fue negativo.".into());
    }
    let (sbc, da, capex, buy, div, debt) = (or0(s.stock_comp), or0(s.d_and_a), or0(s.capex), or0(s.buybacks), or0(s.dividends), or0(s.debt_payment));
    let fcf = ocf - capex;
    if fcf <= 0.0 {
        return (String::new(), "El flujo de caja libre de ese ejercicio fue negativo: el diagrama solo muestra flujos positivos.".into());
    }

    let parts: [(&str, &'static str, &'static str, f64); 4] =
        [("sbc", "Pago en acciones", PINK, sbc), ("ni", "Utilidad neta", TEAL, ni), ("da", "Depreciación", BLUE, da), ("wc", "Capital de trabajo", GREY, ocf - ni - sbc - da)];
    let mut g = Sankey::new(title, ocf);
    let (mut pos, mut neg): (Vec<(&str, f64)>, Vec<(&str, f64)>) = (vec![], vec![]);
    let mut pos_sum = 0.0;
    for (id, label, color, v) in parts {
        if v > EPS {
            pos.push((id, v));
            pos_sum += v;
            g.node(id, label, color, 0, v);
        } else if v < -EPS {
            neg.push((id, v));
        }
    }
    g.node("ocf", "Flujo operativo", GREEN, 1, ocf);
    for (id, v) in &neg {
        let label = parts.iter().find(|p| p.0 == *id).map_or("", |p| p.1);
        g.node(&format!("neg-{id}"), &format!("{label} (uso)"), GREY, 1, -v);
    }
    g.node("fcf", "Flujo libre", GREEN, 2, fcf);
    let retained = fcf - buy - div - debt;
    if retained < 0.0 {
        g.node("reserve", "Caja acumulada", GREY, 2, -retained);
    }
    g.node("capex", "CapEx", ORANGE, 3, capex);
    g.node("buy", "Recompras", PINK, 3, buy);
    g.node("div", "Dividendos", AMBER, 3, div);
    g.node("debt", "Pago de deuda", RED, 3, debt);
    if retained > 0.0 {
        g.node("ret", "Caja retenida", TEAL, 3, retained);
    }

    for (id, v) in &pos {
        g.link(id, "ocf", v * ocf / pos_sum);
        for (nid, nv) in &neg {
            g.link(id, &format!("neg-{nid}"), v * (-nv) / pos_sum);
        }
    }
    g.link("ocf", "capex", capex);
    g.link("ocf", "fcf", fcf);
    let payouts = buy + div + debt;
    if retained >= 0.0 {
        g.link("fcf", "buy", buy);
        g.link("fcf", "div", div);
        g.link("fcf", "debt", debt);
        g.link("fcf", "ret", retained);
    } else {
        for (id, v) in [("buy", buy), ("div", div), ("debt", debt)] {
            g.link("fcf", id, v * fcf / payouts);
            g.link("reserve", id, v * (-retained) / payouts);
        }
    }
    (g.svg(), String::new())
}

/// Pares de diagramas por ejercicio, o `null` si la empresa no tiene estados.
pub fn new_flows(c: &Company, fin: &str) -> Value {
    if c.statements.is_empty() {
        return Value::Null;
    }
    let years: Vec<Value> = c
        .statements
        .iter()
        .map(|s| {
            let (income, income_note) = income_flow(s, format!("{} · {}: ingresos", c.name, s.label));
            let (cash, cash_note) = cash_flow(s, format!("{} · {}: caja", c.name, s.label));
            json!({"Label": s.label, "Date": s.date, "Income": income, "Cash": cash, "IncomeNote": income_note, "CashNote": cash_note})
        })
        .collect();
    json!({"Currency": fin, "Years": years})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn statement() -> Statement {
        Statement {
            date: "2025-12-31".into(),
            label: "FY2025".into(),
            revenue: Some(1000.0),
            gross_profit: Some(600.0),
            operating_income: Some(300.0),
            pretax_income: Some(320.0),
            net_income: Some(250.0),
            sga: Some(150.0),
            rnd: Some(100.0),
            ocf: Some(350.0),
            stock_comp: Some(30.0),
            d_and_a: Some(40.0),
            capex: Some(80.0),
            buybacks: Some(100.0),
            dividends: Some(50.0),
            debt_payment: Some(10.0),
            ..Default::default()
        }
    }

    #[test]
    fn income_diagram_has_every_stage() {
        let (svg, note) = income_flow(&statement(), "Acme · FY2025: ingresos".into());
        assert_eq!(note, "");
        for t in ["Ingresos", "Utilidad bruta", "Costo de ventas", "Gastos operativos", "SG&amp;A", "I+D", "Utilidad operativa", "Otros ingresos", "Antes de impuestos", "Impuestos", "Utilidad neta"] {
            assert!(svg.contains(&format!("<tspan class=\"n\">{t}</tspan>")), "{t}");
        }
        assert!(svg.starts_with(r#"<svg viewBox="0 0 800 400" role="img" aria-label="Acme · FY2025: ingresos">"#));
        assert!(svg.contains("1,0 B") || svg.contains("1.000"), "{svg}");
        assert!(svg.contains("100%") && svg.ends_with("</svg>"));
    }

    #[test]
    fn income_diagram_explains_why_it_cannot_be_drawn() {
        let mut s = statement();
        s.gross_profit = None;
        assert!(income_flow(&s, String::new()).1.starts_with("Sin costo de ventas"));
        let mut s = statement();
        s.revenue = None;
        assert!(income_flow(&s, String::new()).1.starts_with("Faltan datos del estado de resultados"));
        let mut s = statement();
        s.net_income = Some(-5.0);
        assert!(income_flow(&s, String::new()).1.starts_with("Ese ejercicio terminó con pérdida"));
        s = statement();
        s.gross_profit = Some(1200.0);
        assert!(income_flow(&s, String::new()).1.starts_with("La utilidad bruta informada supera"));
    }

    #[test]
    fn cash_diagram_and_its_failures() {
        let (svg, note) = cash_flow(&statement(), "Acme: caja".into());
        assert_eq!(note, "");
        for t in ["Flujo operativo", "Flujo libre", "CapEx", "Recompras", "Dividendos", "Pago de deuda", "Caja retenida", "Utilidad neta", "Capital de trabajo"] {
            assert!(svg.contains(&format!("<tspan class=\"n\">{t}</tspan>")), "{t}");
        }
        let mut s = statement();
        s.capex = Some(400.0);
        assert!(cash_flow(&s, String::new()).1.starts_with("El flujo de caja libre"));
        s.ocf = None;
        assert!(cash_flow(&s, String::new()).1.starts_with("Faltan datos del flujo de caja"));
    }

    #[test]
    fn negative_working_capital_is_shown_as_a_use() {
        let mut s = statement();
        s.ocf = Some(300.0); // 300 - 250 - 30 - 40 = -20
        let (svg, _) = cash_flow(&s, String::new());
        assert!(svg.contains("Capital de trabajo (uso)"), "{svg}");
    }

    #[test]
    fn flows_are_absent_without_statements() {
        assert!(new_flows(&Company { statements: vec![], ..empty_company() }, "USD").is_null());
    }

    fn empty_company() -> Company {
        serde_json::from_str(r#"{"ticker":"X","name":"X","universe":"sp500","price":null,"market_cap":null,"verdict":"na","categories":[]}"#).unwrap()
    }
}
