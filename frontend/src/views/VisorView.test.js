// Pruebas de VisorView: JSON por sección, paginación, orden, filtros, cambio de sección, escapado del texto y marca de fila.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-01

import { olvidarJSON } from '../lib/fetch-json.js';
import { afterEach, clic, describe, esperar, expect, fn, it, montar as montarVista, poner, simularJSON, texto } from '../pruebas.js';
import './VisorView.js';

const COLS = ['ticker', 'nombre', 'ret_1m'];

function seccion(id, n, nombre = (i) => `Empresa ${i}`) {
  const rows = Array.from({ length: n }, (_, i) => [`T${String(i + 1).padStart(2, '0')}`, nombre(i + 1), i + 1]);
  return {
    id, cols: COLS, text: [true, true, false], search: [0, 1], rows,
    cells: rows.map((r) => [
      { t: r[0], c: '', h: `https://stockanalysis.com/stocks/${r[0].toLowerCase()}/` },
      { t: r[1], c: 'name', n: r[1] },
      { t: `${r[2]}.0%`, c: 'pos r' },
    ]),
  };
}

const pagina = (secs) => ({
  Date: '2026-11-18',
  Sections: secs.map(([ID, Count]) => ({
    ID, Label: ID, Count,
    Cols: [
      { Name: 'ticker', Label: 'Ticker', Text: true, Kind: 'text' },
      { Name: 'nombre', Label: 'Nombre', Text: true, Kind: 'text' },
      { Name: 'ret_1m', Label: 'Ret 1m', Text: false, Kind: 'range' },
    ],
  })),
});

let pedidos;

async function montar(datos, secs = [['acciones', 30], ['etf', 2]]) {
  pedidos = fn((url) => {
    if (url === 'data/visor.json') return { Page: 'visor', Body: pagina(secs), DocTitle: 'Visor' };
    return datos[url.replace(/^visor\//, '').replace(/\.json$/, '')] ?? null;
  });
  simularJSON(pedidos);
  return montarVista('vista-visor');
}

const $ = (el, sel) => el.querySelector(sel);
const $$ = (el, sel) => [...el.querySelectorAll(sel)];
const visibles = (w) => $$(w, '.wrap:not([style*="display: none"]) tbody tr[data-i]').map((tr) => texto($(tr, 'td')));
const sortBtn = (w, j) => $$(w, '.wrap:not([style*="display: none"]) .sort')[j];

describe('VisorView', () => {
  afterEach(() => document.body.replaceChildren());

  it('pinta solo la primera página de la sección y el contador de la pestaña', async () => {
    const w = await montar({ acciones: seccion('acciones', 30), etf: seccion('etf', 2) });
    expect(visibles(w)).toHaveLength(12);
    expect(visibles(w)[0]).toBe('T01');
    expect(texto($(w, '.seg .n'))).toBe('30');
    expect($(w, 'tr.empty').getAttribute('hidden')).not.toBeNull();
    expect(pedidos.mock.calls.filter((c) => c[0].startsWith('visor/'))).toHaveLength(1);
    expect($(w, '#pager').getAttribute('hidden')).toBeNull();
  });

  it('pagina con los botones del paginador', async () => {
    const w = await montar({ acciones: seccion('acciones', 30) }, [['acciones', 30]]);
    await clic($(w, '[data-go="next"]'));
    expect(visibles(w)[0]).toBe('T13');
    await clic($(w, '[data-go="last"]'));
    expect(visibles(w)).toEqual(['T25', 'T26', 'T27', 'T28', 'T29', 'T30']);
  });

  it('ordena por columna numérica y de texto', async () => {
    const w = await montar({ acciones: seccion('acciones', 30) }, [['acciones', 30]]);
    await clic(sortBtn(w, 2));
    expect(visibles(w)[0]).toBe('T30');
    await clic(sortBtn(w, 2));
    expect(visibles(w)[0]).toBe('T01');
    await clic(sortBtn(w, 0));
    expect(visibles(w)[0]).toBe('T01');
    await clic(sortBtn(w, 0));
    expect(visibles(w)[0]).toBe('T30');
  });

  it('busca varios tickers y filtra por rango', async () => {
    const w = await montar({ acciones: seccion('acciones', 30) }, [['acciones', 30]]);
    await poner($(w, '#q'), 't03, t07');
    expect(visibles(w)).toEqual(['T03', 'T07']);
    await poner($(w, '#q'), '');
    await poner($(w, 'input[data-key="min"]'), '28');
    expect(visibles(w)).toEqual(['T28', 'T29', 'T30']);
    expect($(w, '#clear').getAttribute('hidden')).toBeNull();
    expect(texto($(w, '.seg .n'))).toBe('3');
    await clic($(w, '#clear'));
    expect(visibles(w)).toHaveLength(12);
    expect($(w, '#clear').getAttribute('hidden')).not.toBeNull();
  });

  it('cambia de sección bajando su JSON una sola vez', async () => {
    const w = await montar({ acciones: seccion('acciones', 30), etf: seccion('etf', 2) });
    const botones = $$(w, '.seg button');
    await clic(botones[1]);
    await esperar();
    expect(visibles(w)).toEqual(['T01', 'T02']);
    expect(texto($(botones[1], '.n'))).toBe('2');
    expect(texto($(botones[0], '.n'))).toBe('30');
    // Sin la memoria de fetchJSON, un nuevo pedido de la vista llegaría otra vez a la red.
    olvidarJSON();
    await clic(botones[0]);
    await clic(botones[1]);
    await esperar();
    expect(pedidos.mock.calls.filter((c) => c[0].startsWith('visor/'))).toHaveLength(2);
  });

  it('escapa el texto de las celdas', async () => {
    const w = await montar({ acciones: seccion('acciones', 2, () => '<img src=x onerror="window.hackeado=1"> & Co') }, [['acciones', 2]]);
    expect($(w, 'tbody img')).toBeNull();
    expect(texto($$($(w, 'tbody tr[data-i]'), 'td')[1])).toBe('<img src=x onerror="window.hackeado=1"> & Co');
    expect(window.hackeado).toBeUndefined();
  });

  it('marca una fila y la conserva al paginar', async () => {
    const w = await montar({ acciones: seccion('acciones', 30) }, [['acciones', 30]]);
    await clic($(w, 'tbody tr[data-i="2"]'));
    expect(texto($($(w, 'tr.marked'), 'td'))).toBe('T03');
    await clic($(w, '[data-go="next"]'));
    expect($(w, 'tr.marked')).toBeNull();
    await clic($(w, '[data-go="prev"]'));
    expect(texto($($(w, 'tr.marked'), 'td'))).toBe('T03');
    await clic($(w, 'tr.marked'));
    expect($(w, 'tr.marked')).toBeNull();
  });

  it('avisa si no se pudo bajar la sección', async () => {
    const w = await montar({}, [['acciones', 30]]);
    expect(visibles(w)).toHaveLength(0);
    expect($(w, 'tr.empty').getAttribute('hidden')).toBeNull();
    expect(texto($(w, 'tr.empty'))).toContain('No se pudieron cargar');
  });
});
