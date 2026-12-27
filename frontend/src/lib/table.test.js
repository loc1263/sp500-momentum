// Pruebas de la lógica pura de las tablas (table.js): normalización de filas del backend, filtros, orden, vistas y paginación.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-01

import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { coincide, enVista, filaCompacta, filaInline, filtrarOrdenar, irA, paginar, sortValue } from './table.js';

const cell = (t, extra = {}) => ({ t, ...extra });
const fila = (nombre, valor, cat, { scored = '1' } = {}) =>
  filaCompacta({
    q: `${nombre} ${cat}`.toLowerCase(),
    a: { cat, scored },
    k: [cell(nombre, { c: 'name' }), cell(`${valor} u`, { c: 'r', v: valor === null ? '' : String(valor) })],
  });

const FILAS = [fila('Alfa', 5, 'A'), fila('Beta', 20, 'B'), fila('Gamma', 1, 'A', { scored: '0' }), fila('Delta', null, 'B'), fila('Epsilon', 12, 'A')];
const base = { filters: {}, bools: {}, q: '', sort: null, desc: false, original: true };
const nombres = (rows) => rows.map((r) => r.cells[0].text);

describe('normalización', () => {
  it('lleva las filas compactas y las inline al mismo modelo', () => {
    const c = filaCompacta({ c: 'x', h: 'visor.html', q: 'a', a: { k: '1' }, k: [cell('T', { s: true, w: 'v1', i: 'ayuda' })] });
    const i = filaInline({ Class: 'x', Href: 'visor.html', Search: 'a', Attrs: { k: '1' }, Cells: [{ Text: 'T', Strong: true, Views: 'v1', Title: 'ayuda' }] });
    assert.deepStrictEqual(c, i);
    const { text, strong, views, title } = c.cells[0];
    assert.deepStrictEqual({ text, strong, views, title }, { text: 'T', strong: true, views: 'v1', title: 'ayuda' });
  });

  it('descarta enlaces peligrosos y deja los relativos y http(s)', () => {
    assert.equal(filaCompacta({ h: 'javascript:alert(1)', k: [] }).href, '#');
    assert.equal(filaCompacta({ k: [cell('x', { h: 'data:text/html,x' })] }).cells[0].href, '#');
    assert.equal(filaCompacta({ h: 'empresa.html#AAPL', k: [cell('x', { h: 'https://stockanalysis.com/a/' })] }).href, 'empresa.html#AAPL');
  });
});

describe('orden', () => {
  it('sortValue: crudo si existe; si no null en numéricas y el texto en las de texto', () => {
    assert.equal(sortValue('5', 'x', 'num'), 5);
    assert.equal(sortValue(undefined, 'x', 'num'), null);
    assert.equal(sortValue('', 'Texto', 'text'), 'Texto');
  });

  it('ordena por columna numérica (nulos al final) y de texto', () => {
    const t = ['text', 'num'];
    assert.deepStrictEqual(nombres(filtrarOrdenar(FILAS, { ...base, original: false, sort: 1, desc: false }, t)), ['Gamma', 'Alfa', 'Epsilon', 'Beta', 'Delta']);
    assert.deepStrictEqual(nombres(filtrarOrdenar(FILAS, { ...base, original: false, sort: 1, desc: true }, t)), ['Beta', 'Epsilon', 'Alfa', 'Gamma', 'Delta']);
    assert.deepStrictEqual(nombres(filtrarOrdenar(FILAS, { ...base, original: false, sort: 0 }, t)), ['Alfa', 'Beta', 'Delta', 'Epsilon', 'Gamma']);
  });

  it('con original se conserva el orden de origen', () => {
    assert.deepStrictEqual(nombres(filtrarOrdenar(FILAS, { ...base, sort: 1 }, ['text', 'num'])), ['Alfa', 'Beta', 'Gamma', 'Delta', 'Epsilon']);
  });
});

describe('filtros', () => {
  it('filtra por selector, casilla y búsqueda', () => {
    assert.deepStrictEqual(nombres(filtrarOrdenar(FILAS, { ...base, filters: { cat: 'A' } }, [])), ['Alfa', 'Gamma', 'Epsilon']);
    assert.deepStrictEqual(nombres(filtrarOrdenar(FILAS, { ...base, filters: { cat: 'A' }, bools: { scored: true } }, [])), ['Alfa', 'Epsilon']);
    assert.deepStrictEqual(nombres(filtrarOrdenar(FILAS, { ...base, q: 'eps' }, [])), ['Epsilon']);
    assert.deepStrictEqual(filtrarOrdenar(FILAS, { ...base, q: 'zzz' }, []), []);
  });

  it('un filtro vacío no filtra y una clave ausente no coincide', () => {
    assert.equal(coincide(FILAS[0], { filters: { cat: '' }, bools: {}, q: '' }), true);
    assert.equal(coincide(FILAS[0], { filters: { otra: 'x' }, bools: {}, q: '' }), false);
  });
});

describe('vistas y paginación', () => {
  it('una celda con vistas solo se ve si incluye la elegida', () => {
    assert.equal(enVista('v1 v2', 'v2'), true);
    assert.equal(enVista('v2', 'v1'), false);
    assert.equal(enVista('', 'v1'), true);
    assert.equal(enVista('v2', null), true);
  });

  it('pagina y acota la página pedida', () => {
    const primera = paginar(FILAS, 0, 2);
    assert.deepStrictEqual([primera.page, primera.pages], [0, 3]);
    assert.deepStrictEqual(nombres(paginar(FILAS, 2, 2).rows), ['Epsilon']);
    assert.equal(paginar(FILAS, 99, 2).page, 2);
    const { page, pages, rows } = paginar([], 0, 2);
    assert.deepStrictEqual({ page, pages, rows }, { page: 0, pages: 1, rows: [] });
  });

  it('destinos del paginador', () => {
    assert.deepStrictEqual([irA('first', 2, 5, 2), irA('prev', 2, 5, 2), irA('next', 1, 5, 2), irA('last', 0, 5, 2)], [0, 1, 2, 2]);
  });
});
