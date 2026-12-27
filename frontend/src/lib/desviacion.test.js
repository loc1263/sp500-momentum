// Pruebas de desviacion.js: filtros y orden del ranking, recorte del canal de 5 años y SVG de cada canal.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-01

import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { claseBanda, claseCelda, claveZ, columnas, datosCaja, filtrar, fmt, historiaCorta, ordenar, senal, recortar, svgCanal, textoNumerico, zbar } from './desviacion.js';

const fila = (o) => ({ ticker: 'AAA', name: 'Alfa', sector: 'Tech', banda: '-1σ a +1σ', z: 0, z5: 0, bajista: false, slope5_yr_pct: 1, ...o });
const rows = [
  fila({ ticker: 'AAA', z: -3.2 }),
  fila({ ticker: 'BBB', name: 'Beta Corp', sector: 'Salud', z: -1, z5: -3.5, bajista: true, banda: '-1σ a -2σ' }),
  fila({ ticker: 'CCC', name: 'Gamma', z: 2, z5: 1, slope5_yr_pct: -2 }),
];

describe('desviacion.js', () => {
  it('formatea con coma decimal y guion para nulos', () => {
    assert.equal(fmt(1234.5, 1), '1.234,5');
    assert.equal(fmt(null), '—');
  });

  it('clasifica las bandas por color', () => {
    assert.deepStrictEqual([claseBanda('≤ -4σ'), claseBanda('-2σ a -3σ'), claseBanda('-1σ a +1σ'), claseBanda('≥ +3σ')], ['bad', 'warn', 'good', 'info']);
  });

  it('filtra por texto, sector, señal y tendencia', () => {
    const t = (f) => filtrar(rows, f).map((r) => r.ticker);
    assert.deepStrictEqual(t({}), ['AAA', 'BBB', 'CCC']);
    assert.deepStrictEqual(t({ q: 'beta' }), ['BBB']);
    assert.deepStrictEqual(t({ sector: 'Tech' }), ['AAA', 'CCC']);
    assert.deepStrictEqual(t({ sig: 'c10' }), ['AAA']);
    assert.deepStrictEqual(t({ sig: 'c5' }), ['BBB']);
    assert.deepStrictEqual(t({ sig: 'any' }), ['AAA', 'BBB']);
    assert.deepStrictEqual(t({ alcista10: true }), ['AAA', 'CCC']);
    assert.deepStrictEqual(t({ alcista5: true }), ['AAA', 'BBB']);
  });

  it('no cuenta como señal el horizonte que la historia no alcanza', () => {
    const corta = fila({ ticker: 'GEV', z: -3.7, z5: -3.7, z3: -3.7, z1: -3.7, sesiones: 681 });
    assert.equal(historiaCorta(corta, 10), true);
    assert.equal(historiaCorta(corta, 1), false);
    assert.deepStrictEqual([senal(corta, 10), senal(corta, 5), senal(corta, 3), senal(corta, 1)], [false, false, false, true]);
    assert.deepStrictEqual(filtrar([corta], { sig: 'c10' }), []);
    assert.equal(filtrar([corta], { sig: 'any' }).length, 1);
    assert.equal(datosCaja(corta, 5).corta, true);
  });

  it('ordena dejando los nulos al final en ambos sentidos', () => {
    const r = [{ ticker: 'A', v: 2 }, { ticker: 'B', v: null }, { ticker: 'C', v: 1 }];
    assert.deepStrictEqual(ordenar(r, 'v', 1).map((x) => x.ticker), ['C', 'A', 'B']);
    assert.deepStrictEqual(ordenar(r, 'v', -1).map((x) => x.ticker), ['A', 'C', 'B']);
  });

  it('usa z logarítmico solo en ETF', () => {
    assert.deepStrictEqual([claveZ(true), claveZ(false)], ['z_log', 'z']);
  });

  const serie = { x: [0, 5, 10, 15, 20], c: [10, 11, 12, 13, 14], d: ['2020-01-01', '2020-02-01', '2020-03-01', '2020-04-01', '2020-05-01'], a: 10, b: 0.2, sd: 1, s5: 10, a5: 12, b5: 0.1, sd5: 0.5 };

  it('recorta el canal de 5 años con su propia regresión', () => {
    assert.equal(recortar(serie, 10), serie);
    assert.deepStrictEqual(recortar(serie, 5), { x: [0, 5, 10], c: [12, 13, 14], d: serie.d.slice(2), a: 12, b: 0.1, sd: 0.5 });
  });

  it('dibuja las nueve líneas de banda y escapa el ticker', () => {
    const svg = svgCanal(serie, 'A<B', 10);
    assert.equal(svg.match(/σ<\/text>/g).length, 9);
    assert.ok(svg.includes('Canal de 10 años de A&lt;B'));
    assert.ok(!svg.includes('NaN'));
  });

  it('dibuja el canal de 5 años con su propia regresión', () => {
    const svg = svgCanal(serie, 'AAA', 5);
    assert.ok(svg.includes('Canal de 5 años de AAA'));
    assert.ok(!svg.includes('NaN'));
  });

  it('zbar acota el z a ±4 y elige lado y color', () => {
    assert.deepStrictEqual(zbar(-5), { lado: 'right', ancho: 50, color: '#c8202d' });
    assert.deepStrictEqual(zbar(-1), { lado: 'right', ancho: 12.5, color: '#d29922' });
    assert.deepStrictEqual(zbar(1), { lado: 'left', ancho: 12.5, color: '#2da44e' });
    assert.deepStrictEqual(zbar(3.5), { lado: 'left', ancho: 43.75, color: '#3b82f6' });
  });

  it('las columnas cambian de rótulo según ETF y moneda', () => {
    const rot = (...a) => columnas(...a).map((c) => c[1]);
    assert.ok(rot(false, 'USD').includes('Mkt cap (MM)'));
    assert.ok(rot(false, 'CLP').includes('Mkt cap (mil MM $)'));
    assert.ok(!rot(true, 'USD').includes('Mkt cap (MM)'));
    assert.ok(rot(true, 'USD').includes('Categoría'));
    assert.ok(rot(false, 'USD').includes('Sector'));
  });

  it('claseCelda marca z extremo, ticker, nombre y distancias', () => {
    const num = (k) => [k, k, 0];
    assert.equal(claseCelda({ z: -3.5 }, num('z')), 'r neg');
    assert.equal(claseCelda({ z: 3 }, num('z')), 'r pos');
    assert.equal(claseCelda({ z5: 3 }, num('z5')), 'r');
    assert.equal(claseCelda({ ticker: 'A' }, ['ticker', 'Ticker', 1]), 'strong');
    assert.equal(claseCelda({ name: 'A' }, ['name', 'Empresa', 1]), 'name');
    assert.equal(claseCelda({ dist_m3_pct: 2 }, num('dist_m3_pct')), 'r neg');
    assert.equal(claseCelda({ dist_m4_pct: null }, num('dist_m4_pct')), 'r');
  });

  it('textoNumerico usa un decimal en porcentajes y capitalización', () => {
    assert.equal(textoNumerico({ mcap_bn: 1234.56 }, 'mcap_bn'), '1.234,6');
    assert.equal(textoNumerico({ dist_m3_pct: -2.34 }, 'dist_m3_pct'), '-2,3');
    assert.equal(textoNumerico({ close: 2.5 }, 'close'), '2,50');
    assert.equal(textoNumerico({ close: null }, 'close'), '—');
  });

  it('datosCaja elige los datos del canal de 10 o de 5 años', () => {
    const r = { z: 1, z5: 2, banda: 'a', banda5: 'b', slope_yr_pct: 3, slope5_yr_pct: -4, m3: 10, m3_5: 11, m4: 5, m4_5: 6, bajista: false, sesiones: 2000 };
    assert.deepStrictEqual(datosCaja(r, 10), { z: 1, banda: 'a', pendiente: 3, m3: 10, m4: 5, bajista: false, corta: true });
    assert.deepStrictEqual(datosCaja(r, 5), { z: 2, banda: 'b', pendiente: -4, m3: 11, m4: 6, bajista: true, corta: false });
    const r3 = { z3: -3.2, banda3: 'c', slope3_yr_pct: 7, m3_3: 21, m4_3: 16, z1: 0.5, banda1: 'd', slope1_yr_pct: -1, m3_1: 31, m4_1: 26 };
    assert.deepStrictEqual(datosCaja(r3, 3), { z: -3.2, banda: 'c', pendiente: 7, m3: 21, m4: 16, bajista: false, corta: false });
    assert.deepStrictEqual(datosCaja(r3, 1), { z: 0.5, banda: 'd', pendiente: -1, m3: 31, m4: 26, bajista: true, corta: false });
  });
});
