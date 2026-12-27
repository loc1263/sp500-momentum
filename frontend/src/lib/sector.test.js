// Pruebas de sector.js: fechas, filas de cada gráfico y SVG de barras.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-03

import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { colorSector, fecha, filasBarras, filasPeriodo, filasSenal, indiceDesde, lista, pct, refBarras, restar, svgBarras } from './sector.js';

const D = {
  ultima: '2026-12-03',
  fechas: ['2026-06-01', '2026-11-03', '2026-11-26', '2026-12-02', '2026-12-03'],
  series: [
    { tk: 'A', nombre: 'Alfa', px: [100, 100, 100, 110, 120] },
    { tk: 'B', nombre: 'Beta', px: [null, 50, 55, 50, 45] },
  ],
  sectores: [
    { tk: 'A', nombre: 'Alfa', ret5: 0.1, ret5_ant: 0.05, ret5_hace20: 0.01, ret20: 0.2, ret20_ant: 0.1, ret20_hace20: 0.02 },
    { tk: 'B', nombre: 'Beta', ret5: -0.1, ret5_ant: 0, ret5_hace20: 0.03, ret20: -0.2, ret20_ant: -0.1, ret20_hace20: 0.04 },
  ],
  bench: { tk: 'SPY', ret5: 0.01, ret20: 0.02, px: [100, 100, 101, 101, 102] },
  senal: { top: 1, estrategia: 'retorno de 12 meses', ranking: [{ tk: 'B', ret: 0.3 }, { tk: 'A', ret: 0.2 }] },
};

describe('sector.js', () => {
  it('formatea porcentajes y fechas', () => {
    assert.equal(pct(0.1234), '+12.34%');
    assert.equal(pct(-0.05, 1), '-5.0%');
    assert.equal(fecha('2026-12-03'), '3 dic');
    assert.equal(fecha('2026-01-15', true), '15 ene 2026');
    assert.equal(lista('XLB+XLE'), 'XLB · XLE');
  });

  it('resta meses sin pasar del primer día y busca el índice de una fecha', () => {
    assert.equal(restar(D, 1), '2026-11-03');
    assert.equal(restar(D, 1200), '2026-06-01');
    assert.equal(indiceDesde(D.fechas, '2026-11-10'), 2);
    assert.equal(indiceDesde(D.fechas, '2030-01-01'), 4);
  });

  it('ordena las barras del mejor al peor y arma la referencia', () => {
    assert.deepStrictEqual(filasBarras(D, 'ret20').map((f) => f.tk), ['A', 'B']);
    const [{ v, ant, ant2 }] = filasBarras(D, 'ret5');
    assert.deepStrictEqual({ v, ant, ant2 }, { v: 0.1, ant: 0.05, ant2: 0.01 });
    assert.deepStrictEqual(refBarras(D, 'ret20'), { tk: 'SPY', v: 0.02 });
    assert.equal(refBarras({ ...D, bench: undefined }, 'ret20'), null);
  });

  it('calcula el retorno del período, respeta los ocultos y los nulos', () => {
    const { filas, ref } = filasPeriodo(D, 1, 4, new Set());
    assert.deepStrictEqual(filas.map((f) => [f.tk, +f.v.toFixed(4)]), [['A', 0.2], ['B', -0.1]]);
    assert.ok(Math.abs(ref.v - 0.02) < 0.005);
    assert.deepStrictEqual(filasPeriodo(D, 0, 4, new Set()).filas.map((f) => f.tk), ['A', 'B']);
    assert.deepStrictEqual(filasPeriodo(D, 1, 4, new Set(['A'])).filas.map((f) => f.tk), ['B']);
    assert.deepStrictEqual(filasPeriodo(D, 1, 4, new Set(['A', 'B'])), { filas: [], ref: null });
    assert.deepStrictEqual(filasPeriodo(D, 4, 4, new Set()).filas, []);
  });

  it('deja en gris lo que queda fuera del top en la señal', () => {
    assert.deepStrictEqual(filasSenal(D).map((f) => [f.tk, f.nombre, !!f.tenue]), [['B', 'Beta', false], ['A', 'Alfa', true]]);
  });

  it('asigna a cada sector su color por orden de serie', () => {
    assert.equal(colorSector(D.series, 'B'), 'var(--sx1)');
  });

  it('dibuja barras, marca, segunda barra y referencia', () => {
    const color = (tk) => colorSector(D.series, tk);
    const svg = svgBarras({ filas: filasBarras(D, 'ret20'), ref: refBarras(D, 'ret20'), aria: 'prueba', ancho: 600, color });
    assert.equal(svg.startsWith('<svg'), true);
    assert.ok(svg.includes('aria-label="prueba"'));
    assert.ok(svg.includes('SPY +2.0%'));
    assert.ok(svg.includes('var(--pos)'));
    assert.ok(svg.includes('var(--neg)'));
    assert.ok(svg.includes('hace 20 días: +2.00%'));
    assert.ok(svg.includes('stroke-dasharray="4 4"'));
  });

  it('escapa el texto y avisa cuando no hay filas', () => {
    const vacio = svgBarras({ filas: [], aria: 'a', vacio: 'sin <datos>', ancho: 100, color: () => '' });
    assert.ok(vacio.includes('sin &lt;datos&gt;'));
    assert.ok(vacio.includes('width="280"'));
    const raro = svgBarras({ filas: [{ tk: 'X<', nombre: '&', v: 0.1 }], aria: 'a', ancho: 600, color: () => '#000' });
    assert.ok(raro.includes('X&lt;'));
    assert.ok(!raro.includes('X<'));
  });
});
