// Pruebas de DesviacionView: carga el índice del universo y la serie del instrumento, KPIs, señales, orden, filtros, paginación y errores.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-04

import { beforeEach, clic, describe, esperar, expect, it, montar as montarTag, poner, simularJSON, texto } from '../pruebas.js';
import './DesviacionView.js';

const fila = (ticker, z, extra = {}) => ({
  rank: 1, ticker, name: `${ticker} Corp`, sector: 'Tech', banda: '-1σ a +1σ', banda5: '-1σ a +1σ', z, z5: 0, z3: 0, z1: 0, banda3: '-1σ a +1σ', banda1: '-1σ a +1σ', z_log: z, close: 100, mcap_bn: 50, m3: 80, m4: 60, m3_5: 85, m4_5: 70, m3_3: 85, m4_3: 70, m3_1: 85, m4_1: 70,
  dist_m3_pct: -5, dist_m4_pct: -10, slope_yr_pct: 4, slope5_yr_pct: 3, slope3_yr_pct: 3, slope1_yr_pct: 3, bajista: false, historia_corta: false, sesiones: 2500, ...extra,
});
const serie = { x: [0, 5, 10, 15, 20], c: [10, 11, 12, 13, 14], d: ['2020-01-01', '2020-02-01', '2020-03-01', '2020-04-01', '2020-05-01'], a: 10, b: 0.2, sd: 1, s5: 10, a5: 12, b5: 0.1, sd5: 0.5 };
const universos = [{ ID: 'sp', Label: 'S&P 500', Selected: true }, { ID: 'etf', Label: 'ETF' }];

let datos, series;
let pedidos;

const indice = (id, rows, extra = {}) => ({ id, rows, etf: false, moneda: 'USD', N: 2500, generado: '2026-12-03', ...extra });

async function montar(rows = [fila('AAA', -3.4, { banda: '≤ -4σ', bajista: true }), fila('BBB', 0), fila('CCC', 2.5)], extra = {}) {
  pedidos = [];
  datos = { 'desviacion/sp/index.json': indice('sp', rows, extra) };
  series = (url) => (url.startsWith('desviacion/sp/series/') ? serie : null);
  simularJSON((url) => {
    pedidos.push(url);
    if (url === 'data/desviacion.json') return { Page: 'desviacion', Body: { Universos: universos }, DocTitle: 'Desviación' };
    return datos[url] ?? series(url);
  });
  return montarTag('vista-desviacion');
}

const q = (w, sel) => w.querySelector(sel);
const qq = (w, sel) => [...w.querySelectorAll(sel)];

beforeEach(() => document.body.replaceChildren());

describe('DesviacionView', () => {
  it('carga el universo marcado, el sello, los KPI y selecciona la primera señal', async () => {
    const w = await montar();
    expect(texto(q(w, '#dv-sello'))).toContain('3 acciones');
    expect(qq(w, '.dv-kpi').map((k) => texto(k.querySelector('.dv-n')))).toEqual(['3', '1', '0', '0', '0', 'AAA']);
    expect(qq(w, '.dv-chip').map((c) => c.getAttribute('data-t'))).toEqual(['AAA']);
    expect(pedidos).toContain('desviacion/sp/series/AAA.json');
    expect(texto(q(w, '.dv-kpi[data-k=c10]'))).toContain('acción tocando');
    expect(texto(q(w, '.dv-kpi[data-k=c5]'))).toContain('acciones tocando');
    expect(qq(w, '.dv-caja')).toHaveLength(4);
    expect(q(w, '.dv-caja svg')).not.toBeNull();
    expect(texto(q(w, '.dv-meta'))).toContain('▼ bajista');
  });

  it('sin señales selecciona el instrumento más barato y lo explica', async () => {
    const w = await montar([fila('AAA', -1), fila('BBB', 0)]);
    expect(texto(q(w, '#dv-chips'))).toContain('ninguna acción toca -3σ');
    expect(texto(q(w, '.dv-tk'))).toBe('AAA');
  });

  it('elegir una fila baja su serie y la marca', async () => {
    const w = await montar();
    await clic(q(w, 'tr[data-t=CCC]'));
    await esperar();
    expect(pedidos).toContain('desviacion/sp/series/CCC.json');
    expect(texto(q(w, '.dv-tk'))).toBe('CCC');
    expect([...q(w, 'tr[data-t=CCC]').classList]).toContain('marked');
  });

  it('avisa si la serie no baja', async () => {
    const w = await montar();
    series = () => null;
    await clic(q(w, 'tr[data-t=BBB]'));
    await esperar();
    expect(texto(q(w, '.dv-caja'))).toContain('No se pudo cargar el gráfico.');
  });

  it('ordena por columna alternando el sentido', async () => {
    const w = await montar();
    const tickers = () => qq(w, 'tbody tr').map((r) => r.getAttribute('data-t'));
    expect(tickers()).toEqual(['AAA', 'BBB', 'CCC']);
    await clic(q(w, '.sort[data-k=z]'));
    expect(tickers()).toEqual(['CCC', 'BBB', 'AAA']);
    await clic(q(w, '.sort[data-k=ticker]'));
    expect(tickers()).toEqual(['AAA', 'BBB', 'CCC']);
    expect(texto(q(w, 'th[aria-sort=ascending]'))).toContain('Ticker');
  });

  it('filtra por texto, sector y señal y avisa cuando no hay resultados', async () => {
    const w = await montar([fila('AAA', -3.4), fila('BBB', 0, { sector: 'Salud' }), fila('CCC', 2.5)]);
    await poner(q(w, '#dv-q'), 'bbb');
    expect(qq(w, 'tbody tr')).toHaveLength(1);
    await poner(q(w, '#dv-q'), '');
    await poner(q(w, '#dv-fs'), 'Salud');
    expect(qq(w, 'tbody tr')).toHaveLength(1);
    await poner(q(w, '#dv-fs'), '');
    await poner(q(w, '#dv-fm'), 'c10');
    expect(qq(w, 'tbody tr').map((r) => r.getAttribute('data-t'))).toEqual(['AAA']);
    await poner(q(w, '#dv-q'), 'zzz');
    expect(texto(q(w, 'tbody'))).toContain('Sin resultados');
    await poner(q(w, '#dv-fd'), true);
    await poner(q(w, '#dv-fd5'), true);
    await poner(q(w, '#dv-fb'), '≥ +3σ');
  });

  it('«Todos» marca y desmarca los cuatro plazos y refleja las marcas parciales', async () => {
    const w = await montar([fila('AAA', -3.4), fila('BBB', 0, { slope1_yr_pct: -2 }), fila('CCC', 2.5, { bajista: true })]);
    const plazos = () => ['#dv-fd', '#dv-fd5', '#dv-fd3', '#dv-fd1'].map((id) => q(w, id).checked);
    const todos = q(w, '#dv-fdt');
    await poner(todos, true);
    expect(plazos()).toEqual([true, true, true, true]);
    expect(qq(w, 'tbody tr').map((r) => r.getAttribute('data-t'))).toEqual(['AAA']);
    await poner(q(w, '#dv-fd3'), false);
    expect([todos.checked, todos.indeterminate]).toEqual([false, true]);
    await poner(q(w, '#dv-fd3'), true);
    expect([todos.checked, todos.indeterminate]).toEqual([true, false]);
    await poner(todos, false);
    expect(plazos()).toEqual([false, false, false, false]);
    expect(qq(w, 'tbody tr')).toHaveLength(3);
    await poner(todos, true);
    await clic(q(w, '.dv-kpi[data-k=""]'));
    expect(plazos()).toEqual([false, false, false, false]);
  });

  it('los KPI filtran por señal o seleccionan la más barata', async () => {
    const w = await montar();
    await clic(q(w, '.dv-kpi[data-k=c10]'));
    expect(q(w, '#dv-fm').value).toBe('c10');
    expect(qq(w, 'tbody tr')).toHaveLength(1);
    await clic(q(w, '.dv-kpi[data-k=""]'));
    expect(qq(w, 'tbody tr')).toHaveLength(3);
    await clic(q(w, '.dv-kpi[data-k=barata]'));
    await esperar();
    expect(texto(q(w, '.dv-tk'))).toBe('AAA');
  });

  it('pagina el ranking de a 50 filas', async () => {
    const rows = Array.from({ length: 120 }, (_, i) => fila(`T${String(i).padStart(3, '0')}`, i / 10 - 3));
    const w = await montar(rows);
    expect(qq(w, 'tbody tr')).toHaveLength(50);
    await clic(q(w, '[data-go=next]'));
    expect(texto(q(w, '.pager .cur'))).toBe('Página 2 de 3');
    await clic(q(w, '[data-go=last]'));
    expect(qq(w, 'tbody tr')).toHaveLength(20);
    await clic(q(w, '[data-go=prev]'));
    await clic(q(w, '[data-go=first]'));
    expect(texto(q(w, '.pager .cur'))).toBe('Página 1 de 3');
  });

  it('cambiar a un universo de ETF o IPSA ajusta rótulos y notas', async () => {
    const w = await montar();
    datos['desviacion/etf/index.json'] = indice('etf', [fila('SPY', -1, { z_log: -1.5 })], { etf: true, moneda: 'CLP' });
    await clic(q(w, '[data-u=etf]'));
    await esperar();
    expect(texto(q(w, '#dv-sello'))).toContain('1 ETF');
    expect(texto(q(w, '#dv-sello'))).toContain('pesos chilenos');
    expect(q(w, '#dv-nota-etf')).not.toBeNull();
    expect(q(w, '#dv-nota-clp')).not.toBeNull();
    expect(q(w, '[data-u=etf]').getAttribute('aria-selected')).toBe('true');
  });

  it('si el universo no baja muestra el aviso y oculta el contenido', async () => {
    const w = await montar();
    await clic(q(w, '[data-u=etf]'));
    await esperar();
    expect(texto(q(w, '#dv-estado'))).toBe('No se pudo cargar este universo.');
    expect(q(w, '#dv-contenido')).toBeNull();
  });

  it('una serie con historia corta lo indica en el canal de 10 años', async () => {
    const w = await montar([fila('AAA', -3.4, { historia_corta: true, sesiones: 600 })]);
    expect(texto(q(w, '.dv-meta'))).toContain('historia corta (600 sesiones)');
  });
});
