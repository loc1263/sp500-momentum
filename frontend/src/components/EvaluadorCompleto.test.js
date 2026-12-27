// Pruebas de la tabla completa del evaluador: encabezados verdes, color por nivel, búsqueda y paginación.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-17

import { afterEach, clic, describe, expect, it, montar as crear, poner, simularJSON, texto } from '../pruebas.js';
import './EvaluadorCompleto.js';

const fila = (t, nombre, extra = {}) => [{ t }, { t: nombre }, { t: '12,5 %', n: true, ...extra }];
const datos = {
  head: [{ t: 'Ticker' }, { t: 'Empresa' }, { t: 'Margen neto (%)', g: true }],
  rows: [fila('AAA', 'Alfa', { k: 'good' }), fila('BBB', 'Beta', { k: 'bad' }), ...Array.from({ length: 30 }, (_, i) => fila(`Z${i}`, `Zeta ${i}`))],
};

afterEach(() => (document.body.innerHTML = ''));

const $ = (w, s) => w.querySelector(s);
const $$ = (w, s) => [...w.querySelectorAll(s)];

async function montar(resp) {
  simularJSON((ruta) => (ruta === 'tablas/evaluador-completo.json' ? resp : null));
  return crear('evaluador-completo');
}

describe('EvaluadorCompleto', () => {
  it('marca en verde los encabezados destacados y colorea las celdas por nivel', async () => {
    const w = await montar(datos);
    expect($$($$(w, 'thead tr')[0], 'th').map((t) => t.classList.contains('verde'))).toEqual([false, false, true]);
    const celdas = $$($$(w, 'tbody tr')[0], 'td');
    expect([...celdas[2].classList]).toEqual(expect.arrayContaining(['good', 'r']));
    expect($$($$(w, 'tbody tr')[1], 'td')[2].classList.contains('bad')).toBe(true);
  });

  it('pagina de a 25 y la búsqueda filtra por ticker o nombre', async () => {
    const w = await montar(datos);
    expect($$(w, '[data-completa-row]')).toHaveLength(25);
    await clic($(w, '[data-go=next]'));
    expect($$(w, '[data-completa-row]')).toHaveLength(7);
    await poner($(w, '[data-completa-search]'), 'beta');
    expect($$(w, '[data-completa-row]').map(texto)).toEqual(['BBBBeta12,5 %']);
    await poner($(w, '[data-completa-search]'), 'nada');
    expect($(w, 'tbody').textContent).toContain('Ninguna empresa coincide');
  });

  it('filtra por color solo en las columnas que traen colores y los filtros se combinan con la búsqueda', async () => {
    const w = await montar(datos);
    expect($$(w, '[data-color-filter]').map((x) => x.getAttribute('data-color-filter'))).toEqual(['2']);
    await poner($(w, '[data-color-filter="2"]'), 'bad');
    expect($$(w, '[data-completa-row]').map(texto)).toEqual(['BBBBeta12,5 %']);
    await poner($(w, '[data-color-filter="2"]'), 'none');
    expect($$(w, '[data-completa-row]')).toHaveLength(25);
    await poner($(w, '[data-completa-search]'), 'aaa');
    expect($$(w, '[data-completa-row]')).toHaveLength(0);
  });

  it('«Limpiar filtros» borra la búsqueda y los colores, y se desactiva sin filtros', async () => {
    const w = await montar(datos);
    const boton = $(w, '[data-completa-clear]');
    expect(boton.getAttribute('disabled')).not.toBeNull();
    await poner($(w, '[data-completa-search]'), 'beta');
    await poner($(w, '[data-color-filter="2"]'), 'bad');
    expect(boton.getAttribute('disabled')).toBeNull();
    await clic(boton);
    expect($(w, '[data-completa-search]').value).toBe('');
    expect($(w, '[data-color-filter="2"]').value).toBe('');
    expect($$(w, '[data-completa-row]')).toHaveLength(25);
    expect(boton.getAttribute('disabled')).not.toBeNull();
  });

  it('avisa si no baja el JSON', async () => {
    const w = await montar(null);
    expect(w.textContent).toContain('No se pudo cargar la tabla completa.');
  });
});
