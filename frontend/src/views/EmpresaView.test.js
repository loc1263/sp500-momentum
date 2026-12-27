// Pruebas de EmpresaView: carga de la ficha por el hash de la ruta, ejercicio elegido en los diagramas de flujos y título de la pestaña.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-01

import { claveEmpresa } from '../lib/empresa.js';
import { router } from '../lib/router.js';
import { beforeEach, describe, esperar, expect, fn, it, montar as montarTag, poner, simularJSON, texto } from '../pruebas.js';
import './EmpresaView.js';

const base = { Ticker: 'OKTA', Name: 'Okta', TickerHref: 'https://stockanalysis.com/stocks/okta/', Verdict: { Level: 'good', Text: 'Bien' }, Facts: 'hechos', Sections: [] };
const ficha = { ...base, Flows: { Currency: 'USD', Years: [{ Label: 'FY2026', Date: '2026-01-31', Income: '<svg class="s1"></svg>' }, { Label: 'FY2025', Date: '2025-01-31', IncomeNote: 'sin datos' }] } };

let pedidos;

async function montar(hash, datos) {
  pedidos = fn((url) => (url === 'data/empresa.json' ? { Page: 'empresa', SiteName: 'Momentum y Scores', DocTitle: 'Momentum y Scores · Evaluador de empresas' } : datos(url)));
  simularJSON(pedidos);
  await router.push(`/empresa.html${hash}`);
  return montarTag('vista-empresa');
}

const q = (w, sel) => w.querySelector(sel);
const qq = (w, sel) => [...w.querySelectorAll(sel)];

describe('claveEmpresa', () => {
  it('pone en mayúsculas y reemplaza lo raro por «_», igual que el backend', () => {
    expect(claveEmpresa('#okta')).toBe('OKTA');
    expect(claveEmpresa('#brk/b')).toBe('BRK_B');
    expect(claveEmpresa('#brk-b')).toBe('BRK-B');
    expect(claveEmpresa('')).toBe('');
    expect(claveEmpresa('#%E0%A4%A')).toBe('_E0_A4_A');
  });
});

describe('EmpresaView', () => {
  beforeEach(() => {
    document.body.replaceChildren();
    document.title = '';
  });

  it('pide empresas/<TICKER>.json con la clave en mayúsculas y pone el título', async () => {
    const w = await montar('#okta', async () => ficha);
    expect(pedidos).toHaveBeenCalledWith('empresas/OKTA.json');
    expect(texto(q(w, 'h3 strong'))).toBe('OKTA');
    expect(document.title).toBe('OKTA · Momentum y Scores');
  });

  it('avisa si no hay datos de la empresa', async () => {
    const w = await montar('#zzz', async () => null);
    expect(w.textContent).toContain('No hay datos de esa empresa en el evaluador.');
  });

  it('cambia de empresa cuando cambia el hash', async () => {
    const w = await montar('#okta', async (url) => (url.endsWith('OKTA.json') ? ficha : { ...base, Ticker: 'JPM', Name: 'JPMorgan' }));
    await router.replace({ hash: '#jpm' });
    await esperar();
    expect(texto(q(w, 'h3 strong'))).toBe('JPM');
  });

  it('el ejercicio elegido cambia el diagrama y vuelve al más reciente con otra empresa', async () => {
    const w = await montar('#okta', async () => ficha);
    expect(q(w, '.sankey')).not.toBeNull();
    await poner(q(w, '.flows select'), '1');
    expect(q(w, '.sankey')).toBeNull();
    expect(w.textContent).toContain('sin datos');
    await router.replace({ hash: '#okta2' });
    await esperar();
    expect(q(w, '.sankey')).not.toBeNull();
  });

  const pill = { Level: 'good', Text: 'Bien' };
  const metrica = (extra = {}) => ({ Name: 'ROE', Why: 'porque sí', Value: '20 %', Pill: pill, ...extra });
  const secciones = [
    { ID: 'profit', Title: 'Rentabilidad', Why: 'ayuda', Pill: pill, Kind: 'metrics', Metrics: [metrica(), metrica({ Name: 'ROA', Spark: '<svg class="spark"></svg>', HasRange: true, Lo: '1', Hi: '9', Left: 40, Note: 'una nota' })] },
    { ID: 'trend', Title: 'Tendencia', Why: 'ayuda', Pill: pill, Kind: 'metrics', Wide: true, Metrics: [metrica({ Name: 'EMA', Spark: '<svg class="spark"></svg>', Note: 'sobre la media' }), metrica({ Name: 'RSI' })] },
    { ID: 'peers', Title: 'Competidores', Why: 'ayuda', Pill: pill, Kind: 'peers', Intro: 'Comparación', Peers: {
      Ticker: 'OKTA', Heads: [{ Ticker: 'CRWD', Name: 'CrowdStrike' }],
      Rows: [{ Name: 'P/E', Why: 'precio sobre utilidad', Mine: '20', MineBest: true, Values: [{ Text: '30', Best: false }], Median: '25', Pill: pill }],
    } },
    { ID: 'solo', Title: 'Sin pares', Why: 'ayuda', Pill: pill, Kind: 'peers-none' },
    { ID: 'vacio', Title: 'Vacía', Why: 'ayuda', Pill: pill, Kind: 'empty' },
  ];

  it('pinta cada tipo de sección: métricas, tendencia, competidores, sin pares y vacía', async () => {
    const w = await montar('#okta', async () => ({ ...base, Bank: true, Sections: secciones }));
    expect(w.textContent).toContain('Banco o aseguradora');
    expect(qq(w, '.sec')).toHaveLength(5);
    expect(q(w, '#sec-trend').closest('.sec').classList.contains('wide')).toBe(true);
    expect(qq(w, '.rows .row')).toHaveLength(2);
    expect(q(w, '.rng').getAttribute('aria-label')).toBe('De 1 a 9');
    expect(q(w, '.dot').getAttribute('style')).toContain('left: 40%');
    expect(qq(w, '.mcard')).toHaveLength(2);
    expect(qq(w, '.spark')).toHaveLength(2);
    expect(qq(w, '.note').map(texto)).toEqual(['una nota', 'sobre la media']);
    expect(texto(q(w, 'th[title=CrowdStrike]'))).toBe('CRWD');
    expect([...q(w, 'td.me').classList]).toContain('best');
    expect(w.textContent).toContain('No hay otras empresas de la misma industria');
    expect(w.textContent).toContain('Sin datos suficientes de Yahoo Finance.');
  });

  it('el diagrama de caja usa su propia nota cuando falta', async () => {
    const f = { ...ficha, Flows: { Currency: 'USD', Years: [{ Label: 'FY2026', Date: '2026-01-31', Cash: '<svg class="c1"></svg>', IncomeNote: 'sin resultados' }, { Label: 'FY2025', Date: '2025-01-31', CashNote: 'sin caja' }] } };
    const w = await montar('#okta', async () => f);
    expect(q(w, '.c1')).not.toBeNull();
    expect(w.textContent).toContain('sin resultados');
    await poner(q(w, '.flows select'), '1');
    expect(w.textContent).toContain('sin caja');
  });

  it('sin diagramas no falla', async () => {
    const w = await montar('#jpm', async () => base);
    expect(q(w, '.flows')).toBeNull();
  });
});
