// Pruebas del Panel SP500 y PanelTable: contenido desde su JSON, orden, paginación, CSV, detalles por hash y datos de Plotly (simulado).
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-03

import '../components/PanelTable.js';
import { PlotlyChart } from '../components/PlotlyChart.js';
import { router } from '../lib/router.js';
import { afterEach, beforeEach, clic as pulsar, describe, esperar, expect, fijarGlobal, fn, it, montar as crearElemento, poner, restaurarGlobales, simularJSON, spyOn, texto } from '../pruebas.js';
import './PanelCarteraView.js';
import './PanelCarterasView.js';
import './PanelEmpresasView.js';
import './PanelFichaView.js';
import './PanelRiesgoView.js';
import './PanelScreeningView.js';
import './PanelView.js';

const plotly = { react: fn(async () => {}), purge: fn() };
PlotlyChart.cargarPlotly = async () => plotly;

// Intercepta la descarga y devuelve el texto de cada archivo generado.
async function descargar(boton) {
  const crear = spyOn(URL, 'createObjectURL').mockImplementation(() => 'blob:x');
  const liberar = spyOn(URL, 'revokeObjectURL').mockImplementation(() => {});
  const enlace = spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});
  try {
    await pulsar(boton);
    expect(crear).toHaveBeenCalledTimes(1);
    expect(enlace).toHaveBeenCalled();
    return await crear.mock.calls[0][0].text();
  } finally {
    crear.mockRestore();
    liberar.mockRestore();
    enlace.mockRestore();
  }
}

const fila = (simbolo, extra = {}) => ({ rank: 1, simbolo, nombre: `${simbolo} Inc`, sector: 'Tech', capitalizacion: 1e11, calidad: 80, valor: 60, puntaje: 70, roe: 0.2, margen_operativo: 0.3, deuda_neta_ebitda: 1.5, crec_ingresos: 0.1, pe: 20, ev_ebitda: 12, fcf_yield: 0.04, alertas: [], ...extra });
const parametros = { peso_calidad: 0.5, peso_valor: 0.5, grupos_calidad: ['Rentabilidad'], grupos_valor: ['Múltiplos'], tasa_libre_riesgo: 0.0425, dias_bolsa_anio: 252, min_sesiones: 252, umbral_alerta_diaria: 0.4, top_general: 2, top_por_sector: 1, cantidad_extremos: 2 };

const cuerpos = {
  'data/panel.json': { fecha_datos: '2026-12-03', desde: '2021-12-06', empresas: 500, con_puntaje: 491, sectores: 11, sesiones: 1250, top: [fila('AAA'), fila('BBB')], revisar: [fila('SND')], sin_puntaje: [{ simbolo: 'V', motivo: 'sin valor: faltan múltiplos válidos' }] },
  'data/panel-screening.json': {
    parametros, sectores: ['Tech'], fecha_datos: '2026-12-03', con_puntaje: 2,
    puntos: [{ simbolo: 'AAA', nombre: 'AAA Inc', sector: 'Tech', valor: 60, calidad: 80 }], top: [fila('AAA'), fila('BBB')],
    por_sector: [{ sector: 'Tech', total: 75, filas: [fila('AAA')] }], sin_puntaje: [{ simbolo: 'CCC', motivo: 'sin capitalización' }, { simbolo: 'DDD', motivo: 'sin valor' }], revisar: [],
  },
  'data/panel-riesgo.json': {
    parametros, sectores: ['Tech'], fecha_datos: '2026-12-03', empresas: 500, referencia: { nombre: 'S&P 500 (^GSPC)', tasa_libre: 0.0425, fuente_tasa: '^IRX, promedio del período' },
    puntos: [{ simbolo: 'AAA', nombre: 'AAA Inc', sector: 'Tech', vol: 0.3, cagr: 0.15, sharpe: 1.2, max_dd: -0.3 }, { simbolo: 'BBB', nombre: 'BBB Inc', sector: 'Tech', vol: 0.25, cagr: 0.1, sharpe: 0.8, max_dd: -0.2 }],
    fechas: ['2026-12-02', '2026-12-03'], indice: [100, 101], caida: [0, 0],
    mejores: [{ simbolo: 'AAA', nombre: 'AAA Inc', sector: 'Tech', sharpe: 1.2, vol: 0.3, cagr: 0.15 }], peores: [{ simbolo: 'BBB', nombre: 'BBB Inc', sector: 'Tech', sharpe: 0.8 }],
    por_sector: [{ sector: 'Tech', empresas: 75, cagr: 0.12, vol: 0.28, sharpe: 1, max_dd: -0.3, beta: 1.1 }], correlacion: { sectores: ['Tech'], matriz: [[1]] },
    n_movimientos: 1, movimientos: [{ simbolo: 'AAA', nombre: 'AAA Inc', mov_extremos: 2 }],
  },
  'data/panel-empresas.json': {
    sectores: ['Salud', 'Tech'],
    filas: [{ simbolo: 'AAA', nombre: 'Alfa Corp', sector: 'Tech', capitalizacion: 5e11 }, { simbolo: 'BBB', nombre: 'Beta Salud', sector: 'Salud', capitalizacion: 1e11 }, { simbolo: 'CCC', nombre: 'Gamma', sector: 'Tech', capitalizacion: 2e10 }],
  },
  'data/panel-carteras.json': {
    ultimo_periodo: '2026-09-30', vigentes: 1,
    gestores: [
      { id: '1', slug: 'ana', nombre: 'Fondo Ana', persona: 'Ana', ultimo_periodo: '2026-09-30', valor_total: 2e9, n_posiciones: 30, concentracion_top10: 0.6, pct_sp500: 0.9, top: [{ ticker: 'AAA', emisor: 'AAA Inc', peso: 0.2 }], vigente: true },
      { id: '2', slug: 'luis', nombre: 'Fondo Luis', persona: 'Luis', ultimo_periodo: '2025-09-30', valor_total: 1e9, n_posiciones: 10, concentracion_top10: 0.9, pct_sp500: 0.5, top: [], vigente: false },
    ],
    repetidas: [{ ticker: 'AAA', emisor: 'AAA Inc', valor: 1e9, n_gestores: 2, gestores: [{ slug: 'ana', nombre: 'Fondo Ana' }, { slug: 'x', nombre: 'Otro' }] }],
    compras: [{ ticker: 'AAA', emisor: 'AAA Inc', nuevas: 1, aumentadas: 1, reducidas: 0, vendidas: 0 }], ventas: [],
  },
};

const trimestre = { fin: '2026-09-30', periodo: 'Q3', ingresos_q: 100, utilidad_neta_q: 20, margen_bruto: 0.5, margen_operativo: 0.3, margen_neto: 0.2, margen_fcf: 0.1, utilidad_neta_ttm: 80, fcf_ttm: 50, ebitda_ttm: 120, deuda_neta_ebitda: 1, razon_corriente: 1.5, cobertura_intereses: 10 };
const ficha = {
  simbolo: 'AAA', fecha_datos: '2026-12-03', referencia: { nombre: 'S&P 500 (^GSPC)' }, tasa_libre_riesgo: 0.0425,
  precio: { cierre: [10, 11], ajustado: [10, 11] }, trimestres: [trimestre], perfil: [{ eje: 'Calidad', grupo: 'Rentabilidad', metrica: 'ROE', percentil: 90 }],
  empresa: { simbolo: 'AAA', nombre: 'AAA Inc', sector: 'Tech', subindustria: 'Software', precio: 11, fecha_precio: '2026-12-03', capitalizacion: 5e11, acciones: 'promedio_diluido', ultimo_periodo: '2026-09-30', puntaje: 70, calidad: 80, valor: 60, rank_sector: 3, empresas_sector: 75, pe: 20, roe: 0.2, corr_mercado: 0.7, alertas: ['ROE > 100%'] },
  mediana_sector: { pe: 25, roe: 0.15 },
  comparables: [{ simbolo: 'BBB', nombre: 'BBB Inc', capitalizacion: 1e11 }],
  gestores: [{ slug: 'ana', persona: 'Ana', nombre: 'Fondo Ana', peso: 0.05, estado: 'nueva' }],
};
const periodo = (p, pos, extra = {}) => ({ periodo: p, presentado: '2026-11-14', valor_total: 1e9, n_posiciones: pos.length, n_opciones: 0, valor_sp500: 8e8, posiciones: pos, vendidas: [], ...extra });
const posicion = (t, estado, peso = 0.1) => ({ ticker: t, emisor: `${t} Inc`, clases: 'COM', valor: peso * 1e9, acciones: 1000, peso, estado, variacion: estado === 'aumentada' ? 0.2 : null });
const cartera = {
  id: '1', slug: 'ana', nombre: 'Fondo Ana', persona: 'Ana', vigente: false, ultimo_periodo_global: '2026-09-30',
  resumen: { cik: 123, nombre: 'Fondo Ana', persona: 'Ana', concentracion_top10: 0.6 },
  periodos: [periodo('2026-06-30', [posicion('AAA', null)]), periodo('2026-09-30', [posicion('AAA', 'aumentada'), posicion('NEW', 'nueva')], { vendidas: [{ ticker: 'OLD', emisor: 'OLD Inc', valor_anterior: 5e8 }] })],
};

const fichaB = {
  ...ficha, simbolo: 'BBB', precio: { cierre: [20, 21], ajustado: [20, 21] }, gestores: [],
  empresa: { ...ficha.empresa, simbolo: 'BBB', nombre: 'BBB Inc', subindustria: 'Hardware' },
  comparables: [{ simbolo: 'AAA', nombre: 'AAA Inc', capitalizacion: 5e11 }],
};

async function montar(nombre, hash = '', cuerpo = cuerpos[`data/${nombre}.json`] ?? null) {
  simularJSON((url) => {
    if (url === `data/${nombre}.json`) return { Page: nombre, Body: cuerpo, DocTitle: 'Panel SP500' };
    if (url === 'panel/fichas/AAA.json') return ficha;
    if (url === 'panel/fichas/BBB.json') return fichaB;
    if (url === 'panel/carteras/ana.json') return cartera;
    if (url === 'panel/fechas.json') return ['2026-12-02', '2026-12-03'];
    return null;
  });
  await router.push(`/${nombre}.html${hash}`);
  const el = await crearElemento(`vista-${nombre}`);
  await esperar();
  return el;
}

const todos = (el, selector) => [...el.querySelectorAll(selector)];
const filasDe = (el, i = 0) => todos(todos(el, 'table')[i], 'tbody tr').map((tr) => todos(tr, 'td').map(texto));

describe('PanelTable', () => {
  const columnas = [{ titulo: 'Nombre', valor: (f) => f.n, alinea: 'l', enlace: (f) => `panel-ficha.html#${f.n}` }, { titulo: 'Valor', valor: (f) => f.v, formato: (v) => (v == null ? '–' : `${v}u`) }];
  const filas = [{ n: 'b', v: 2 }, { n: 'a', v: 10 }, { n: 'c', v: null }];

  beforeEach(() => document.body.replaceChildren());
  const primeras = (el) => todos(el, 'tbody tr').map((tr) => texto(tr.querySelector('td')));

  it('ordena al pulsar un encabezado, alterna el sentido y deja los vacíos al final', async () => {
    const el = await crearElemento('panel-table', { columnas, filas });
    expect(primeras(el)).toEqual(['b', 'a', 'c']);
    await pulsar(todos(el, 'th button')[1]);
    expect(primeras(el)).toEqual(['b', 'a', 'c']); // 2, 10, vacío
    await pulsar(todos(el, 'th button')[1]);
    expect(primeras(el)).toEqual(['a', 'b', 'c']); // 10, 2, vacío
    expect(todos(el, 'th')[1].getAttribute('aria-sort')).toBe('descending');
    await pulsar(todos(el, 'th button')[0]);
    expect(primeras(el)).toEqual(['a', 'b', 'c']);
  });

  it('enlaza las celdas con enlace y no ordena si se pide sin orden', async () => {
    const el = await crearElemento('panel-table', { columnas, filas, ordenable: false });
    expect(el.querySelector('td a').getAttribute('href')).toBe('panel-ficha.html#b');
    expect(todos(el, 'th button')).toHaveLength(0);
  });

  it('descarga el CSV de las filas que se ven', async () => {
    const el = await crearElemento('panel-table', { columnas, filas, descargable: 'prueba.csv' });
    const csv = await descargar(el.querySelector('.pn-barra button'));
    expect(csv).toContain('Nombre,Valor');
    expect(csv).toContain('a,10u');
  });
});

describe('vistas del Panel SP500', () => {
  beforeEach(() => {
    document.body.replaceChildren();
    // Sin IntersectionObserver los gráficos se dibujan aunque queden fuera de la pantalla.
    fijarGlobal('IntersectionObserver', undefined);
    plotly.react.mockClear();
    plotly.purge.mockClear();
  });
  afterEach(restaurarGlobales);

  it('el resumen muestra las tarjetas, los accesos y las mejores empresas', async () => {
    const w = await montar('panel');
    expect(w.textContent).toContain('491');
    expect(todos(w, '.pn-acceso')).toHaveLength(4);
    expect(w.querySelector('.pn-acceso').getAttribute('href')).toBe('panel-screening.html');
    expect(filasDe(w)).toHaveLength(2);
  });

  it('el screening dibuja la dispersión y una tabla por sector, y lista las empresas sin puntaje', async () => {
    const w = await montar('panel-screening');
    expect(w.textContent).toContain('Top 2 global');
    expect(w.textContent).toContain('Tech · top 1 de 75');
    expect(w.textContent).toContain('Sin puntaje (2)');
    expect(w.textContent).toContain('CCC: sin capitalización');
    expect(w.textContent).toContain('DDD: sin valor');
    expect(plotly.react).toHaveBeenCalledTimes(1);
    expect(plotly.react.mock.calls[0][1][0].name).toBe('Tech');
  });

  it('el riesgo explica el método con la tasa y la referencia, y dibuja tres gráficos', async () => {
    const w = await montar('panel-riesgo');
    expect(w.textContent).toContain('tasa libre de riesgo 4,25%');
    expect(w.textContent).toContain('S&P 500 (^GSPC)');
    expect(w.textContent).toContain('Movimientos diarios extremos (1 acciones)');
    expect(plotly.react).toHaveBeenCalledTimes(3);
  });

  it('las empresas se filtran por texto y por sector', async () => {
    const w = await montar('panel-empresas');
    expect(filasDe(w)).toHaveLength(3);
    await poner(w.querySelector('input[type=search]'), 'beta');
    expect(filasDe(w).map((f) => f[0])).toEqual(['BBB']);
    await poner(w.querySelector('input[type=search]'), '');
    await poner(w.querySelector('select'), 'Tech');
    expect(filasDe(w).map((f) => f[0])).toEqual(['AAA', 'CCC']);
    expect(w.textContent).toContain('2 empresas');
  });

  // 60 empresas: las 40 primeras de Tech; la capitalización baja con el número.
  const muchas = {
    sectores: ['Salud', 'Tech'],
    filas: Array.from({ length: 60 }, (_, i) => ({ simbolo: `E${String(i + 1).padStart(2, '0')}`, nombre: `Empresa ${i + 1}`, sector: i < 40 ? 'Tech' : 'Salud', capitalizacion: (100 - i) * 1e9 })),
  };
  const simbolos = (w) => filasDe(w).map((f) => f[0]);
  const paginaActual = (w) => texto(w.querySelector('.pager .cur'));
  const ir = (w, go) => pulsar(w.querySelector(`.pager [data-go=${go}]`));

  it('las empresas se ven de a 25 y se recorren con el paginador', async () => {
    const w = await montar('panel-empresas', '', muchas);
    expect(simbolos(w)).toHaveLength(25);
    expect(simbolos(w)[0]).toBe('E01');
    expect(paginaActual(w)).toBe('Página 1 de 3');
    await ir(w, 'next');
    expect(paginaActual(w)).toBe('Página 2 de 3');
    expect(simbolos(w)[0]).toBe('E26');
    await ir(w, 'last');
    expect(simbolos(w)).toEqual(['E51', 'E52', 'E53', 'E54', 'E55', 'E56', 'E57', 'E58', 'E59', 'E60']);
    await ir(w, 'prev');
    expect(paginaActual(w)).toBe('Página 2 de 3');
    await ir(w, 'first');
    expect(simbolos(w)[0]).toBe('E01');
  });

  it('filtrar u ordenar las empresas vuelve a la primera página', async () => {
    const w = await montar('panel-empresas', '', muchas);
    await ir(w, 'last');
    await poner(w.querySelector('select'), 'Tech');
    expect(paginaActual(w)).toBe('Página 1 de 2');
    expect(simbolos(w)[0]).toBe('E01');
    await ir(w, 'next');
    await poner(w.querySelector('input[type=search]'), 'empresa');
    expect(paginaActual(w)).toBe('Página 1 de 2');
    await ir(w, 'next');
    await pulsar(w.querySelector('th button'));
    expect(paginaActual(w)).toBe('Página 1 de 2');
    expect(simbolos(w)[0]).toBe('E01');
    await ir(w, 'next');
    await pulsar(w.querySelector('th button'));
    expect(paginaActual(w)).toBe('Página 1 de 2');
    expect(simbolos(w)[0]).toBe('E40');
  });

  it('el CSV de empresas lleva todas las filas filtradas y ordenadas, no solo la página', async () => {
    const w = await montar('panel-empresas', '', muchas);
    await poner(w.querySelector('select'), 'Tech');
    await pulsar(w.querySelector('th button'));
    await pulsar(w.querySelector('th button'));
    await ir(w, 'next');
    const lineas = (await descargar(w.querySelector('.pn-barra button'))).trim().split('\r\n');
    expect(lineas).toHaveLength(41);
    expect(lineas[1].split(',')[0]).toBe('E40');
    expect(lineas[40].split(',')[0]).toBe('E01');
  });

  it('la ficha sale del hash y muestra medianas, avisos, gráficos, gestores y comparables', async () => {
    const w = await montar('panel-ficha', '#aaa');
    expect(w.textContent).toContain('AAA Inc');
    expect(w.textContent).toContain('Software · datos al 2026-12-03');
    expect(w.textContent).toContain('sector: 25,0x'); // mediana del P/E
    expect(w.textContent).toContain('#3 de 75 en su sector');
    expect(w.textContent).toContain('promedio ponderado de acciones diluidas');
    expect(w.textContent).toContain('ROE > 100%');
    expect(w.textContent).toContain('Gestores que la tienen (13F · 1)');
    expect(w.textContent).toContain('Comparables · Software');
    expect(plotly.react.mock.calls.length).toBeGreaterThanOrEqual(6);
    const precio = plotly.react.mock.calls.find((c) => c[1][0].name === 'Cierre');
    expect(precio[1][0].x).toEqual(['2026-12-02', '2026-12-03']);
    expect(document.title).toBe('AAA · AAA Inc');
  });

  it('la ficha avisa si no existe la empresa del hash', async () => {
    const w = await montar('panel-ficha', '#zzz');
    expect(w.textContent).toContain('No hay datos de esa empresa');
  });

  it('las carteras listan gestores, marcan el 13F atrasado y muestran el consenso', async () => {
    const w = await montar('panel-carteras');
    expect(filasDe(w)).toHaveLength(2);
    expect(w.querySelector('td a').getAttribute('href')).toBe('panel-cartera.html#ana');
    expect(w.textContent).toContain('Con 13F atrasado (no cuentan en el consenso): Luis (2025-09-30)');
    expect(w.textContent).toContain('al menos dos de los 1 gestores con 13F vigente');
  });

  it('la cartera de un gestor sale del hash, avisa el 13F atrasado y muestra movimientos y evolución', async () => {
    const w = await montar('panel-cartera', '#Ana');
    expect(w.textContent).toContain('13F al 2026-09-30');
    expect(w.textContent).toContain('13F atrasado.');
    expect(w.textContent).toContain('Movimientos frente al 2026-06-30');
    const movs = filasDe(w, 1).map((f) => f[0]);
    expect(movs).toEqual(['AAA Inc', 'NEW Inc', 'OLD Inc']); // aumentada, nueva y la vendida
    expect(plotly.react).toHaveBeenCalledTimes(3);
  });

  it('al cambiar el hash, la ficha se conserva y actualiza tablas, gráficos y título', async () => {
    const w = await montar('panel-ficha', '#AAA');
    const [primerGrafico] = todos(w, 'plotly-chart');
    plotly.react.mockClear();
    await router.push('/panel-ficha.html#BBB');
    await esperar();
    expect(w.querySelector('h3 strong').textContent).toBe('BBB');
    expect(w.textContent).toContain('Comparables · Hardware');
    expect(w.textContent).not.toContain('Gestores que la tienen');
    expect(filasDe(w).map((f) => f[0])).toEqual(['AAA']);
    expect(todos(w, 'plotly-chart')[0]).toBe(primerGrafico);
    const precio = plotly.react.mock.calls.find((c) => c[1][0].name === 'Cierre');
    expect(precio[1][0].y).toEqual([20, 21]);
    expect(document.title).toBe('BBB · BBB Inc');

    // Un repintado sin datos nuevos no vuelve a dibujar los gráficos.
    plotly.react.mockClear();
    w.requestUpdate();
    await esperar();
    expect(plotly.react).not.toHaveBeenCalled();
  });
});
