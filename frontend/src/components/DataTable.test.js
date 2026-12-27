// Pruebas de DataTable: filas desde un JSON (src) y filas inline, paginación, orden, filtros, vistas de columnas, escapado y avisos.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-01

import { html } from '../../vendor/lit.js';
import { router } from '../lib/router.js';
import { afterEach, beforeEach, clic, describe, esperar, expect, fijarGlobal, fn, it, montar as crear, poner, restaurarGlobales, texto } from '../pruebas.js';
import './DataTable.js';

const COLS = [
  { Label: 'Nombre', Num: false, Dir: 'asc' },
  { Label: 'Valor', Num: true, Dir: 'desc' },
  { Label: 'Extra', Num: true, Dir: 'desc', Views: 'v2' },
];

const cell = (t, extra = {}) => ({ t, ...extra });
const fila = (nombre, valor, cat, { scored = '1', extra = '9' } = {}) => ({
  q: `${nombre} ${cat}`.toLowerCase(),
  a: { cat, scored },
  k: [cell(nombre, { c: 'name' }), cell(`${valor} u`, { c: 'r', v: valor === null ? '' : String(valor) }), cell(extra, { w: 'v2', c: 'r', v: extra })],
});
const FILAS = [fila('Alfa', 5, 'A'), fila('Beta', 20, 'B'), fila('Gamma', 1, 'A', { scored: '0' }), fila('Delta', null, 'B'), fila('Epsilon', 12, 'A')];

const controles = ({ state, count, alCambiar }) => html`<div class="tfilters">
  <select data-filter="cat" @change=${alCambiar('filters', 'cat')}>${['', 'A', 'B'].map((v) => html`<option value=${v} .selected=${v === state.filters.cat}>${v || 'Todos'}</option>`)}</select>
  <input type="search" data-search .value=${state.search} @input=${alCambiar('search')}>
  <input type="checkbox" data-filter-bool="scored" .checked=${!!state.bools.scored} @change=${alCambiar('bools', 'scored')}>
  <select data-view @change=${alCambiar('view')}>${[['v1', '1'], ['v2', '2']].map(([v, t]) => html`<option value=${v} .selected=${v === state.view}>${t}</option>`)}</select>
  <span data-count>${count}</span></div>`;

afterEach(() => {
  restaurarGlobales();
  document.body.innerHTML = '';
});

// fetchJSON recuerda cada URL: cada prueba usa la suya.
let n = 0;

async function montar(datos, props = {}) {
  fijarGlobal('fetch', fn(async () => (datos ? { ok: true, json: async () => datos } : { ok: false })));
  return crear('data-table', { src: `tablas/x${++n}.json`, cols: COLS, pageSize: 2, initial: { filters: { cat: '' }, bools: { scored: false }, view: 'v1' }, emptyText: 'Ninguno coincide.', colspan: 3, controles, ...props });
}

const $ = (w, s) => w.querySelector(s);
const $$ = (w, s) => [...w.querySelectorAll(s)];
const nombres = (w) => $$(w, 'tbody tr[data-row]').map((tr) => texto(tr.querySelector('td')));
const sortBtn = (w, j) => $$(w, 'thead .sort')[j];
const limpiar = async () => {
  document.body.innerHTML = '';
  await router.replace('/');
};

describe('DataTable con las filas en un JSON', () => {
  beforeEach(limpiar);

  it('muestra «Cargando…» y luego solo la primera página', async () => {
    let entregar;
    fijarGlobal('fetch', fn(() => new Promise((r) => (entregar = () => r({ ok: true, json: async () => ({ rows: FILAS }) })))));
    const w = await crear('data-table', { src: 'tablas/lenta.json', cols: COLS, pageSize: 2, emptyText: 'Ninguno coincide.', colspan: 3 });
    expect($(w, 'tr.empty').getAttribute('hidden')).toBeNull();
    expect(texto($(w, 'tr.empty'))).toBe('Cargando…');
    expect($$(w, 'tbody tr[data-row]')).toHaveLength(0);
    entregar();
    await esperar();
    expect(nombres(w)).toEqual(['Alfa', 'Beta']);
    expect($(w, 'tr.empty').getAttribute('hidden')).not.toBeNull();
    expect(fetch).toHaveBeenCalledTimes(1);
    expect(fetch.mock.calls[0][0]).toBe('/tablas/lenta.json');
  });

  it('pagina con el paginador', async () => {
    const w = await montar({ rows: FILAS });
    expect(texto($(w, '[data-count]'))).toBe('5 de 5');
    expect(texto($(w, '.pager .muted'))).toBe('1–2 de 5');
    await clic($(w, '[data-go="next"]'));
    expect(nombres(w)).toEqual(['Gamma', 'Delta']);
    await clic($(w, '[data-go="last"]'));
    expect(nombres(w)).toEqual(['Epsilon']);
    expect(texto($(w, '.pager .cur'))).toBe('Página 3 de 3');
  });

  it('ordena por columna numérica (nulos al final) y de texto, con aria-sort y flecha', async () => {
    const w = await montar({ rows: FILAS }, { pageSize: 10 });
    await clic(sortBtn(w, 1));
    expect(nombres(w)).toEqual(['Beta', 'Epsilon', 'Alfa', 'Gamma', 'Delta']);
    expect($$(w, 'thead th')[1].getAttribute('aria-sort')).toBe('descending');
    expect(texto(sortBtn(w, 1).querySelector('.arrow'))).toBe('▼');
    await clic(sortBtn(w, 1));
    expect(nombres(w)).toEqual(['Gamma', 'Alfa', 'Epsilon', 'Beta', 'Delta']);
    await clic(sortBtn(w, 0));
    expect(nombres(w)).toEqual(['Alfa', 'Beta', 'Delta', 'Epsilon', 'Gamma']);
  });

  it('filtra por selector, casilla y búsqueda', async () => {
    const w = await montar({ rows: FILAS }, { pageSize: 10 });
    await poner($(w, '[data-filter="cat"]'), 'A');
    expect(nombres(w)).toEqual(['Alfa', 'Gamma', 'Epsilon']);
    expect(texto($(w, '[data-count]'))).toBe('3 de 5');
    await poner($(w, '[data-filter-bool]'), true);
    expect(nombres(w)).toEqual(['Alfa', 'Epsilon']);
    await poner($(w, '[data-search]'), 'eps');
    expect(nombres(w)).toEqual(['Epsilon']);
    await poner($(w, '[data-search]'), 'zzz');
    expect(nombres(w)).toEqual([]);
    expect($(w, 'tr.empty').getAttribute('hidden')).toBeNull();
    expect(texto($(w, 'tr.empty'))).toBe('Ninguno coincide.');
  });

  it('muestra solo las columnas de la vista elegida', async () => {
    const w = await montar({ rows: FILAS });
    const extra = () => $$($(w, 'tbody tr[data-row]'), 'td')[2];
    expect(extra().getAttribute('hidden')).not.toBeNull();
    expect($$(w, 'thead th')[2].getAttribute('hidden')).not.toBeNull();
    await poner($(w, 'select[data-view]'), 'v2');
    expect(extra().getAttribute('hidden')).toBeNull();
    expect($$(w, 'thead th')[2].getAttribute('hidden')).toBeNull();
    await poner($(w, 'select[data-view]'), 'v1');
    expect(extra().getAttribute('hidden')).not.toBeNull();
  });

  it('si se oculta la columna ordenada vuelve al orden de origen', async () => {
    const w = await montar({ rows: FILAS }, { pageSize: 10 });
    await poner($(w, 'select[data-view]'), 'v2');
    await clic(sortBtn(w, 2));
    await poner($(w, 'select[data-view]'), 'v1');
    expect(nombres(w)).toEqual(['Alfa', 'Beta', 'Gamma', 'Delta', 'Epsilon']);
  });

  it('escapa el texto y no deja enlaces peligrosos', async () => {
    const sucia = {
      h: 'javascript:alert(1)',
      k: [
        cell('<img src=x onerror="window.hackeado=1">', { h: 'https://stockanalysis.com/stocks/a/', x: true }),
        cell('1', { h: 'javascript:alert(2)', s: true }),
        cell('2'),
      ],
    };
    const w = await montar({ rows: [sucia, { k: [cell('Punto', { d: 'good', i: 'Bien' }), cell('N', { p: 'warn' }), cell('x', { s: true })] }] });
    expect($(w, 'tbody img')).toBeNull();
    expect(window.hackeado).toBeUndefined();
    const [a1, a2] = $$(w, 'tbody a');
    expect(texto(a1)).toBe('<img src=x onerror="window.hackeado=1">');
    expect(a1.getAttribute('target')).toBe('_blank');
    expect(a1.getAttribute('rel')).toBe('noopener noreferrer');
    expect(a1.querySelector('strong')).not.toBeNull();
    expect(a2.getAttribute('href')).toBe('#');
    expect($(w, 'tbody tr').getAttribute('data-href')).toBe('#');
    const fila2 = $$(w, 'tbody tr[data-row]')[1];
    expect(fila2.querySelector('.dotv.good').getAttribute('title')).toBe('Bien');
    expect(texto(fila2.querySelector('.sr'))).toBe('Punto');
    expect(texto(fila2.querySelector('.pill.warn'))).toBe('N');
    expect(texto(fila2.querySelectorAll('td')[2].querySelector('strong'))).toBe('x');
  });

  it('avisa si no se pudo bajar el JSON', async () => {
    const w = await montar(null);
    expect($(w, 'tr.empty').getAttribute('hidden')).toBeNull();
    expect(texto($(w, 'tr.empty'))).toContain('No se pudieron cargar los datos de la tabla.');
    expect(texto($(w, 'tr.empty button'))).toBe('Reintentar');
    expect(nombres(w)).toEqual([]);
  });

  it('el clic en una fila con destino navega con el router', async () => {
    const w = await montar({ rows: [{ h: 'empresa.html#AAPL', k: [cell('Apple')] }] }, { cols: [{ Label: 'N' }] });
    await router.push('/');
    await clic($(w, 'tbody tr[data-row]'));
    expect(router.ruta.value.fullPath).toBe('/empresa.html#AAPL');
  });
});

describe('DataTable con filas inline', () => {
  it('pagina el orden de origen y no usa fetch', async () => {
    fijarGlobal('fetch', fn());
    const rows = ['Uno', 'Dos', 'Tres'].map((n) => ({ Cells: [{ Text: n, Class: '' }, { Text: '-', Class: 'r', V: '' }], Class: '', Href: '', Search: n.toLowerCase(), Attrs: null }));
    const w = await crear('data-table', { rows, pageSize: 2 });
    expect(nombres(w)).toEqual(['Uno', 'Dos']);
    await clic($(w, '[data-go="next"]'));
    expect(nombres(w)).toEqual(['Tres']);
    expect(fetch).not.toHaveBeenCalled();
  });
});

describe('DataTable con estado en la dirección', () => {
  beforeEach(limpiar);

  it('escribe filtro, orden y página, y los lee al cargar', async () => {
    const w = await montar({ rows: FILAS }, { urlKey: 't' });
    await poner($(w, '[data-filter="cat"]'), 'A');
    await clic($$(w, 'thead .sort')[1]);
    expect(router.ruta.value.query).toMatchObject({ t_f_cat: 'A', t_o: '1' });
    await clic($(w, '[data-go="next"]'));
    expect(router.ruta.value.query.t_p).toBe('2');
    w.remove();

    fijarGlobal('fetch', fn(async () => ({ ok: true, json: async () => ({ rows: FILAS }) })));
    await router.push('/?t_f_cat=B&t_o=1&t_d=1');
    const w2 = await crear('data-table', { src: `tablas/url${++n}.json`, cols: COLS, pageSize: 2, urlKey: 't', initial: { filters: { cat: '' }, bools: { scored: false }, view: 'v1' }, emptyText: 'x', colspan: 3, controles });
    expect(nombres(w2)).toEqual(['Beta', 'Delta']);
  });
});
