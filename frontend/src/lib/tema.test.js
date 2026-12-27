// Pruebas del tema: alterna data-theme y lo guarda; no depende del tema del sistema.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-04

import assert from 'node:assert/strict';
import { afterEach, beforeEach, describe, it, mock } from 'node:test';

const guardado = new Map();
const almacen = {
  getItem: (k) => guardado.get(k) ?? null,
  setItem: (k, v) => guardado.set(k, String(v)),
};
globalThis.document = { documentElement: { dataset: {} } };
// Node 25+ trae su propio localStorage: hay que redefinirlo.
Object.defineProperty(globalThis, 'localStorage', { value: almacen, configurable: true });

let cargas = 0;

// La consulta distinta obliga a evaluar el módulo de nuevo.
async function cargar(inicial = 'dark') {
  document.documentElement.dataset.theme = inicial;
  return import(`./tema.js?n=${++cargas}`);
}

beforeEach(() => guardado.clear());
afterEach(() => mock.restoreAll());

describe('tema', () => {
  it('parte del tema fijado en <html>', async () => {
    const t = await cargar('light');
    assert.equal(t.tema.value, 'light');
    assert.equal(t.etiquetaTema(), '🌙 Oscuro');
  });

  it('alterna, actualiza <html> y recuerda la elección', async () => {
    const t = await cargar('dark');
    assert.equal(t.etiquetaTema(), '☀️ Claro');
    t.alternarTema();
    assert.equal(t.tema.value, 'light');
    assert.equal(document.documentElement.dataset.theme, 'light');
    assert.equal(almacen.getItem('theme'), 'light');
    t.alternarTema();
    assert.equal(document.documentElement.dataset.theme, 'dark');
  });

  it('funciona aunque localStorage falle', async () => {
    const t = await cargar('dark');
    const falla = () => {
      throw new Error('bloqueado');
    };
    for (const m of ['setItem', 'getItem']) mock.method(almacen, m, falla);
    assert.doesNotThrow(() => t.alternarTema());
    assert.equal(t.tema.value, 'light');
  });
});
