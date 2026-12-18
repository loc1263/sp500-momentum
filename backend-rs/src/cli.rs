// Opciones de la línea de comandos (`--nombre valor`, `--nombre=valor` o `-nombre`), con la ayuda de cada comando.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::HashMap;
use std::str::FromStr;

use anyhow::{anyhow, bail, Result};

pub struct Opt {
    pub name: &'static str,
    pub flag: bool,
    pub help: &'static str,
}

pub const fn flag(name: &'static str, help: &'static str) -> Opt {
    Opt { name, flag: true, help }
}

pub const fn value(name: &'static str, help: &'static str) -> Opt {
    Opt { name, flag: false, help }
}

pub struct Flags {
    values: HashMap<String, String>,
    pub args: Vec<String>,
}

pub enum Parsed {
    Run(Flags),
    /// Se pidió la ayuda (ya impresa).
    Help,
}

fn usage(name: &str, description: &str, opts: &[Opt]) -> String {
    let mut s = format!("{description}\n\nUso: topwx {name} [opciones]\n\n  --config string\n        Archivo de configuración (default \"config.toml\")\n");
    for o in opts {
        let kind = if o.flag { "" } else { " valor" };
        s.push_str(&format!("  --{}{kind}\n        {}\n", o.name, o.help));
    }
    s
}

/// Lee `args` según `opts` (más `--config` en todos los comandos); lo que no empieza con `-` queda en `args`.
pub fn parse(name: &str, description: &str, opts: &[Opt], args: &[String]) -> Result<Parsed> {
    let mut f = Flags { values: HashMap::new(), args: vec![] };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let Some(body) = a.strip_prefix("--").or_else(|| a.strip_prefix('-')).filter(|b| !b.is_empty()) else {
            f.args.push(a.clone());
            continue;
        };
        let (key, inline) = match body.split_once('=') {
            Some((k, v)) => (k, Some(v.to_string())),
            None => (body, None),
        };
        if key == "help" || key == "h" {
            eprint!("{}", usage(name, description, opts));
            return Ok(Parsed::Help);
        }
        let is_flag = match key {
            "config" => false,
            k => opts.iter().find(|o| o.name == k).ok_or_else(|| anyhow!("opción no definida: -{k}"))?.flag,
        };
        let v = match (inline, is_flag) {
            (Some(v), _) => v,
            (None, true) => "true".into(),
            (None, false) => it.next().cloned().ok_or_else(|| anyhow!("la opción -{key} necesita un valor"))?,
        };
        f.values.insert(key.to_string(), v);
    }
    Ok(Parsed::Run(f))
}

impl Flags {
    pub fn config(&self) -> String {
        self.values.get("config").cloned().unwrap_or_else(|| "config.toml".into())
    }

    pub fn passed(&self, name: &str) -> bool {
        self.values.contains_key(name)
    }

    pub fn flag(&self, name: &str) -> bool {
        self.values.get(name).is_some_and(|v| v == "true")
    }

    pub fn get<T: FromStr>(&self, name: &str) -> Result<Option<T>> {
        match self.values.get(name) {
            None => Ok(None),
            Some(v) => v.parse().map(Some).map_err(|_| anyhow!("valor inválido para -{name}: {v:?}")),
        }
    }

    pub fn string(&self, name: &str) -> String {
        self.values.get(name).cloned().unwrap_or_default()
    }

    pub fn no_args(&self) -> Result<()> {
        if let Some(a) = self.args.first() {
            bail!("argumento inesperado: {a}");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPTS: &[Opt] = &[flag("no-cache", ""), value("months", ""), value("min-cap-billions", "")];

    fn run(args: &[&str]) -> Result<Flags> {
        let a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        match parse("actual", "d", OPTS, &a)? {
            Parsed::Run(f) => Ok(f),
            Parsed::Help => bail!("ayuda"),
        }
    }

    #[test]
    fn accepts_single_and_double_dash_and_equals() {
        let f = run(&["--no-cache", "-months", "6", "--min-cap-billions=200", "extra"]).unwrap();
        assert!(f.flag("no-cache"));
        assert_eq!(f.get::<i64>("months").unwrap(), Some(6));
        assert_eq!(f.get::<f64>("min-cap-billions").unwrap(), Some(200.0));
        assert!(f.passed("months") && !f.passed("config"));
        assert_eq!(f.config(), "config.toml");
        assert_eq!(f.args, ["extra"]);
        assert!(f.no_args().is_err());
    }

    #[test]
    fn rejects_unknown_missing_and_bad_values() {
        assert!(run(&["--nope"]).is_err());
        assert!(run(&["--months"]).is_err());
        assert!(run(&["--months", "x"]).unwrap().get::<i64>("months").is_err());
        assert_eq!(run(&["--config", "otro.toml"]).unwrap().config(), "otro.toml");
        assert!(run(&["--help"]).is_err());
    }
}
