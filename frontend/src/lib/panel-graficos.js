// Gráficos del Panel SP500: arma la descripción de cada uno (formato de lib/grafico.js) con los datos de su página.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-03

import { METRICAS, num, pct, usd } from './panel.js';

const AZUL = 'var(--s1)';
const ROJO = 'var(--neg)';
const NARANJA = 'var(--s2)';
const VERDE = 'var(--s3)';
const CELESTE = '#9db8e8';
// Color de las series sin uno propio, en orden fijo.
const SERIES = [AZUL, NARANJA, VERDE, 'var(--s4)', 'var(--s5)', 'var(--s6)', 'var(--sx4)', 'var(--sx8)'];

const entero = (v) => num(v, 0);
const pct0 = (v) => pct(v, 0);
// Para los ejes: $100B en vez de $100,0B.
const usdEje = (v) => usd(v).replace(',0', '');

// Color por orden alfabético del sector: no cambia al filtrar.
export function colorSector(sector, sectores) {
  const i = [...sectores].sort().indexOf(sector);
  return i < 0 ? 'var(--muted)' : `var(--sx${i % 11})`;
}

// Cuantil con interpolación lineal (igual que numpy y pandas).
export function cuantil(valores, q) {
  const v = [...valores].sort((a, b) => a - b);
  const pos = (v.length - 1) * q;
  const i = Math.floor(pos);
  return i + 1 < v.length ? v[i] + (v[i + 1] - v[i]) * (pos - i) : v[i];
}

const porSector = (puntos, sectores, punto) =>
  sectores.map((nombre) => ({
    nombre,
    color: colorSector(nombre, sectores),
    puntos: puntos.filter((e) => e.sector === nombre).map((e) => ({ titulo: `${e.simbolo} · ${e.nombre}`, ...punto(e) })),
  }));

export function dispersionCalidadValor(puntos, sectores) {
  return {
    tipo: 'puntos',
    aria: `Calidad y valor de ${puntos.length} empresas, por sector`,
    x: { titulo: 'Valor (más alto = más barata dentro de su sector)', rango: [0, 100], formato: entero },
    y: { titulo: 'Calidad (más alto = mejor negocio dentro de su sector)', rango: [0, 100], formato: entero },
    guias: { x: 50, y: 50 },
    grupos: porSector(puntos, sectores, (e) => ({ x: e.valor, y: e.calidad, detalle: [['Valor', entero(e.valor)], ['Calidad', entero(e.calidad)]] })),
  };
}

export function dispersionRiesgo(puntos, sectores) {
  // Los ejes se acotan a los percentiles 1-99 para que unos pocos casos extremos no aplasten el resto.
  const cagr = puntos.map((e) => e.cagr);
  const vol = puntos.map((e) => e.vol);
  const yMin = cuantil(cagr, 0.01) * 1.15, yMax = cuantil(cagr, 0.99) * 1.15;
  const xMin = cuantil(vol, 0.01) * 0.9, xMax = cuantil(vol, 0.99) * 1.1;
  const fuera = puntos.filter((e) => e.cagr > yMax || e.cagr < yMin || e.vol > xMax || e.vol < xMin);
  return {
    tipo: 'puntos',
    aria: `Retorno anual y volatilidad de ${puntos.length} empresas, por sector`,
    x: { titulo: 'Volatilidad anual', rango: [xMin, xMax], formato: pct0 },
    y: { titulo: 'Retorno anualizado (CAGR)', rango: [yMin, yMax], formato: pct0 },
    nota: fuera.length ? `Fuera de escala: ${fuera.map((e) => `${e.simbolo} (${pct0(e.cagr)}; vol. ${pct0(e.vol)})`).join(', ')}` : '',
    grupos: porSector(puntos, sectores, (e) => ({
      x: e.vol,
      y: e.cagr,
      detalle: [['Retorno anual', pct(e.cagr)], ['Volatilidad', pct(e.vol)], ['Sharpe', num(e.sharpe)], ['Caída máx.', pct0(e.max_dd)]],
    })),
  };
}

const panelCaida = (y) => ({
  titulo: 'Caída',
  formato: pct0,
  detalle: pct,
  peso: 0.4,
  series: [{ nombre: 'Caída desde el máximo', color: ROJO, y, forma: 'area', grosor: 1, continua: true }],
});

export const caidaDesdeMaximo = (v) => {
  let max = -Infinity;
  return v.map((x) => ((max = Math.max(max, x)), x / max - 1));
};

// m: { referencia: { nombre }, fechas, indice, caida } con los valores ausentes en null.
export function mercadoIndice(m) {
  const con = m.fechas.map((_, i) => i).filter((i) => m.indice[i] !== null);
  return {
    tipo: 'series',
    aria: `${m.referencia.nombre} en base 100 y su caída desde el máximo`,
    escala: 'tiempo',
    x: con.map((i) => m.fechas[i]),
    paneles: [
      { titulo: 'Índice', formato: entero, detalle: (v) => num(v, 1), series: [{ nombre: `${m.referencia.nombre} (base 100)`, color: AZUL, y: con.map((i) => m.indice[i]), forma: 'linea' }] },
      panelCaida(con.map((i) => m.caida[i])),
    ],
  };
}

export const correlacionSectores = (c) => ({
  tipo: 'calor',
  aria: `Correlación entre ${c.sectores.length} sectores`,
  titulo: 'Correlación',
  nombres: c.sectores,
  z: c.matriz,
  formato: (v) => num(v, 2),
});

// Precio de cierre con su media móvil y, abajo, la caída desde el máximo del precio ajustado por dividendos y splits.
export function precioCaida(f, fechas, sesionesMedia) {
  const { cierre, ajustado } = f.precio;
  const con = fechas.map((_, i) => i).filter((i) => (cierre[i] ?? ajustado[i] ?? null) !== null);
  const ventana = [];
  const media = con.map((i) => {
    if ((cierre[i] ?? null) === null) return null;
    ventana.push(cierre[i]);
    if (ventana.length > sesionesMedia) ventana.shift();
    return ventana.length === sesionesMedia ? ventana.reduce((a, v) => a + v, 0) / sesionesMedia : null;
  });
  const caidas = caidaDesdeMaximo(con.map((i) => ajustado[i] ?? null).filter((v) => v !== null));
  let k = 0;
  return {
    tipo: 'series',
    aria: 'Precio de cierre, media móvil y caída desde el máximo',
    escala: 'tiempo',
    x: con.map((i) => fechas[i]),
    paneles: [
      {
        titulo: 'Precio (USD)',
        formato: entero,
        detalle: num,
        series: [
          { nombre: 'Cierre', color: AZUL, y: con.map((i) => cierre[i] ?? null), forma: 'linea', continua: true },
          { nombre: `Media ${sesionesMedia} sesiones`, color: NARANJA, y: media, forma: 'linea', grosor: 1.5, continua: true },
        ],
      },
      panelCaida(con.map((i) => ((ajustado[i] ?? null) === null ? null : caidas[k++]))),
    ],
  };
}

export const perfilSector = (perfil) => ({
  tipo: 'barras',
  aria: 'Percentil de cada métrica dentro del sector',
  titulo: 'Percentil (100 = mejor)',
  rango: [0, 100],
  guia: 50,
  formato: entero,
  filas: perfil.map((i) => ({ nombre: `${i.eje} · ${METRICAS[i.metrica] ?? i.metrica}`, v: i.percentil, color: i.eje === 'Calidad' ? AZUL : VERDE, etiqueta: entero(i.percentil) })),
});

function lineas(t, titulo, formato, series, { detalle = formato, tope } = {}) {
  return {
    tipo: 'series',
    aria: `${titulo}: ${series.map(([, nombre]) => nombre).join(', ')}`,
    escala: 'tiempo',
    x: t.map((r) => r.fin),
    paneles: [{
      titulo,
      formato,
      detalle,
      series: series
        .map(([clave, nombre], i) => ({
          nombre,
          color: SERIES[i],
          forma: 'linea',
          marcas: true,
          y: t.map((r) => r[clave] ?? null).map((v) => (v !== null && clave === 'cobertura_intereses' && tope !== undefined ? Math.min(v, tope) : v)),
        }))
        .filter((s) => s.y.some((v) => v !== null)),
    }],
  };
}

export function resultadosTrimestre(t) {
  const serie = (nombre, clave, color) => ({ nombre, color, forma: 'barra', y: t.map((r) => r[clave] ?? null) });
  return {
    tipo: 'series',
    aria: 'Ingresos y utilidad neta de cada trimestre',
    escala: 'categoria',
    x: t.map((r) => r.fin),
    paneles: [{ titulo: 'USD', formato: usdEje, detalle: usd, series: [serie('Ingresos del trimestre', 'ingresos_q', CELESTE), serie('Utilidad neta del trimestre', 'utilidad_neta_q', AZUL)] }],
  };
}

export const margenes = (t) =>
  lineas(t, 'Margen (12 meses)', pct0, [['margen_bruto', 'Bruto'], ['margen_operativo', 'Operativo'], ['margen_neto', 'Neto'], ['margen_fcf', 'FCF']], { detalle: pct });

export const flujo = (t) =>
  lineas(t, 'USD', usdEje, [['utilidad_neta_ttm', 'Utilidad neta (12 m)'], ['fcf_ttm', 'Flujo de caja libre (12 m)'], ['ebitda_ttm', 'EBITDA (12 m)']], { detalle: usd });

export const solidez = (t) =>
  lineas(t, 'Veces', (v) => num(v, Number.isInteger(v) ? 0 : 1), [['deuda_neta_ebitda', 'Deuda neta / EBITDA'], ['razon_corriente', 'Razón corriente'], ['cobertura_intereses', 'Cobertura de intereses (tope 50x)']], { detalle: num, tope: 50 });

// ---- Carteras de gestores (13F)

const ESTADOS = { nueva: AZUL, aumentada: VERDE, reducida: ROJO, igual: CELESTE };

export function topPosiciones(p, n = 15) {
  const top = p.posiciones.slice(0, n);
  const peso = (x) => (x.peso ?? 0) * 100;
  return {
    tipo: 'barras',
    aria: `Las ${top.length} posiciones de mayor peso`,
    titulo: 'Peso en la cartera reportada (%)',
    formato: (v) => num(v, Number.isInteger(v) ? 0 : 1),
    leyenda: Object.entries(ESTADOS).map(([nombre, color]) => ({ nombre: nombre[0].toUpperCase() + nombre.slice(1), color })),
    filas: top.map((x) => ({
      nombre: x.ticker ?? x.emisor,
      v: peso(x),
      color: ESTADOS[x.estado ?? 'igual'],
      etiqueta: `${num(peso(x), 1)}%`,
      ayuda: { titulo: x.emisor, filas: [['Peso', `${num(peso(x), 2)}%`], ['Estado', x.estado ?? 'sin dato']] },
    })),
  };
}

export function evolucionPesos(c, n = 8) {
  const clave = (x) => x.ticker ?? x.emisor;
  return {
    tipo: 'series',
    aria: 'Peso de las mayores posiciones en cada trimestre',
    escala: 'categoria',
    x: c.periodos.map((p) => p.periodo),
    paneles: [{
      titulo: 'Peso (%)',
      formato: (v) => num(v, Number.isInteger(v) ? 0 : 1),
      detalle: (v) => `${num(v, 1)}%`,
      desdeCero: true,
      series: c.periodos.at(-1).posiciones.slice(0, n).map((m, i) => ({
        nombre: clave(m),
        color: SERIES[i % SERIES.length],
        forma: 'linea',
        marcas: true,
        y: c.periodos.map((p) => (p.posiciones.find((x) => clave(x) === clave(m))?.peso ?? 0) * 100),
      })),
    }],
  };
}

// Valor y número de posiciones en paneles separados: son magnitudes distintas y no comparten eje.
export const historialCartera = (c) => ({
  tipo: 'series',
  aria: 'Valor reportado y número de posiciones en cada trimestre',
  escala: 'categoria',
  x: c.periodos.map((p) => p.periodo),
  paneles: [
    { titulo: 'US$ mil millones', formato: (v) => num(v, Number.isInteger(v) ? 0 : 1), detalle: num, series: [{ nombre: 'Valor reportado (US$ mil millones)', color: CELESTE, forma: 'barra', y: c.periodos.map((p) => (p.valor_total ?? 0) / 1e9) }] },
    { titulo: 'Posiciones', formato: (v) => num(v, Number.isInteger(v) ? 0 : 1), detalle: entero, peso: 0.7, desdeCero: true, series: [{ nombre: 'Posiciones', color: NARANJA, forma: 'linea', marcas: true, y: c.periodos.map((p) => p.n_posiciones ?? null) }] },
  ],
});
