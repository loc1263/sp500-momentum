// Pruebas de la lógica pura del Visor (visor.js): búsqueda de varios tickers, filtros por columna, orden y CSV.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-01

import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { filterColumns, filterRows, hasFilter, sortRows, toCsv, toNumber } from './visor.js';

const rows = [
  ['AAA', 'Alfa Corp', 3, 'SUPERA'],
  ['BBB', 'Beta, Inc', null, 'NO SUPERA'],
  ['CCC', 'Gamma "G"', 1, 'SUPERA'],
];
const sec = { cols: ['ticker', 'nombre', 'ret_1m', 'vs_spy'], text: [true, true, false, true], search: [0, 1], rows };
const tickers = (rs) => rs.map((r) => r[0]);

describe('visor.js', () => {
  it('toNumber y hasFilter', () => {
    assert.deepStrictEqual([toNumber(' 5 '), toNumber(''), toNumber('x'), toNumber(null)], [5, null, null, null]);
    assert.equal(hasFilter({ min: '1' }), true);
    assert.equal(hasFilter({ text: '  ' }), false);
    assert.equal(hasFilter(undefined), false);
  });

  it('busca por texto y varios tickers con comas', () => {
    assert.deepStrictEqual(tickers(filterRows(sec, '')), ['AAA', 'BBB', 'CCC']);
    assert.deepStrictEqual(tickers(filterRows(sec, 'gamma')), ['CCC']);
    assert.deepStrictEqual(tickers(filterRows(sec, 'aaa, ccc')), ['AAA', 'CCC']);
  });

  it('filtra por texto, rango y SUPERA / NO SUPERA', () => {
    assert.deepStrictEqual(tickers(filterColumns(sec, rows, { ticker: { text: 'b' } })), ['BBB']);
    assert.deepStrictEqual(tickers(filterColumns(sec, rows, { ret_1m: { min: '2' } })), ['AAA']);
    assert.deepStrictEqual(tickers(filterColumns(sec, rows, { ret_1m: { max: '2' } })), ['CCC']);
    assert.deepStrictEqual(tickers(filterColumns(sec, rows, { vs_spy: { eq: 'SUPERA' } })), ['AAA', 'CCC']);
    assert.equal(filterColumns(sec, rows, {}), rows);
  });

  it('ordena con los nulos al final en ambos sentidos', () => {
    assert.deepStrictEqual(tickers(sortRows(rows, 2, false)), ['CCC', 'AAA', 'BBB']);
    assert.deepStrictEqual(tickers(sortRows(rows, 2, true)), ['AAA', 'CCC', 'BBB']);
    assert.deepStrictEqual(tickers(sortRows(rows, 0, true)), ['CCC', 'BBB', 'AAA']);
    assert.equal(sortRows(rows, null, true), rows);
  });

  it('arma el CSV escapando comas y comillas', () => {
    assert.deepStrictEqual(toCsv(sec, rows).split('\n'), [
      'ticker,nombre,ret_1m,vs_spy',
      'AAA,Alfa Corp,3,SUPERA',
      'BBB,"Beta, Inc",,NO SUPERA',
      'CCC,"Gamma ""G""",1,SUPERA',
    ]);
  });
});
