// Pruebas del dibujo de gráficos: marcas de los ejes, trazos de cada forma, valores ausentes, dato más próximo y textos escapados.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { describe, expect, it } from '../pruebas.js';
import { dibujar, leyenda, marcas, marcasTiempo, masCercano, recortarTexto } from './grafico.js';

const medir = (t) => t.length * 6;
const pintar = (g, extra) => dibujar(g, { W: 600, H: 300, medir, ...extra });
const cuantos = (svg, re) => (svg.match(re) ?? []).length;
const dia = (d) => Date.parse(d);
const serie = (y, extra = {}) => ({ nombre: 'A', color: 'red', y, forma: 'linea', ...extra });
const grafico = (series, extra = {}) => ({ tipo: 'series', escala: 'categoria', x: ['a', 'b', 'c'], paneles: [{ titulo: 'T', formato: String, series }], ...extra });

describe('ejes', () => {
  it('elige valores redondos dentro del rango', () => {
    expect(marcas(0, 100, 5)).toEqual([0, 20, 40, 60, 80, 100]);
    expect(marcas(-0.33, 0, 3)).toEqual([-0.2, 0]);
    expect(marcas(0.12, 0.47, 4)).toEqual([0.2, 0.3, 0.4]);
    expect(marcas(7, 7)).toEqual([7]);
  });

  it('marca días, meses o años según el tramo', () => {
    expect(marcasTiempo(dia('2026-12-18'), dia('2026-12-21'), 6).map((m) => m.texto)).toEqual(['2026-12-18', '2026-12-19', '2026-12-20', '2026-12-21']);
    expect(marcasTiempo(dia('2026-01-15'), dia('2026-12-20'), 5).map((m) => m.texto)).toEqual(['2026-04', '2026-07', '2026-10']);
    expect(marcasTiempo(dia('2021-12-27'), dia('2026-12-24'), 6).map((m) => m.texto)).toEqual(['2022', '2023', '2024', '2025', '2026']);
    expect(marcasTiempo(dia('2026-12-18'), dia('2026-12-18'), 6)).toHaveLength(1);
  });

  it('recorta un texto al ancho disponible', () => {
    expect(recortarTexto('corto', 100, medir)).toBe('corto');
    expect(recortarTexto('un texto largo', 60, medir)).toBe('un texto…');
  });
});

describe('series', () => {
  it('un valor ausente corta la línea, salvo en las continuas', () => {
    const y = [1, null, 3];
    expect(cuantos(pintar(grafico([serie(y)])).svg, /class="gr-linea"/g)).toBe(0);
    expect(cuantos(pintar(grafico([serie(y)])).svg, /<circle/g)).toBe(2);
    expect(cuantos(pintar(grafico([serie(y, { continua: true })])).svg, /class="gr-linea"/g)).toBe(1);
  });

  it('reúne en cada posición los valores de todas las series y omite las apagadas', () => {
    const g = grafico([serie([1, 2, 3]), serie([4, null, 6], { nombre: 'B' })]);
    expect(pintar(g).items.map((i) => i.filas.map((f) => f.valor))).toEqual([['1', '4'], ['2'], ['3', '6']]);
    expect(pintar(g, { oculta: (n) => n === 'A' }).items.map((i) => i.titulo)).toEqual(['a', 'c']);
  });

  it('dibuja barras negativas hacia abajo desde el cero', () => {
    const { svg } = pintar(grafico([serie([5, -5, 0], { forma: 'barra' })]));
    const cero = +svg.match(/class="gr-base"[^>]*y1="([\d.]+)"/)[1];
    const [arriba, abajo] = [...svg.match(/<path d="([^"]+)"/)[1].matchAll(/M[\d.]+ ([\d.]+)V([\d.]+)/g)].map((m) => [+m[1], +m[2]]);
    expect(arriba[0]).toBe(cero);
    expect(arriba[1]).toBeLessThan(cero);
    expect(abajo[1]).toBeGreaterThan(cero);
  });

  it('con un solo punto dibuja una marca centrada y sin datos no falla', () => {
    const uno = pintar(grafico([serie([100])], { escala: 'tiempo', x: ['2026-12-18'] }));
    expect(cuantos(uno.svg, /<circle/g)).toBe(1);
    expect(uno.svg).not.toContain('NaN');
    const nada = pintar(grafico([serie([null, null, null])]));
    expect(nada.items).toHaveLength(0);
    expect(nada.svg).not.toMatch(/NaN|Infinity/);
  });
});

describe('puntos, barras y calor', () => {
  const eje = (rango) => ({ titulo: 'E', rango, formato: String });
  const punto = (x, y) => ({ x, y, titulo: `${x}`, detalle: [] });

  it('no dibuja los puntos fuera de escala y encuentra el más próximo', () => {
    const d = pintar({ tipo: 'puntos', x: eje([0, 10]), y: eje([0, 10]), grupos: [{ nombre: 'S', color: 'red', puntos: [punto(1, 1), punto(9, 9), punto(50, 5)] }] });
    expect(d.items.map((i) => i.titulo)).toEqual(['1', '9']);
    expect(masCercano(d, d.items[1].x + 5, d.items[1].y - 5)).toBe(1);
    expect(masCercano(d, d.items[1].x - 100, d.items[1].y + 60)).toBe(-1);
  });

  it('las barras son proporcionales al valor', () => {
    const d = pintar({ tipo: 'barras', titulo: 'T', formato: String, rango: [0, 100], filas: [50, 100].map((v) => ({ nombre: `n${v}`, v, color: 'red', etiqueta: `${v}` })) });
    const base = d.items[0].caja[0];
    expect((d.items[1].x - base) / (d.items[0].x - base)).toBeCloseTo(2);
    expect(masCercano(d, 0, d.items[1].y + 3)).toBe(1);
  });

  it('el calor omite las celdas sin dato', () => {
    const d = pintar({ tipo: 'calor', titulo: 'C', nombres: ['A', 'B'], z: [[1, 0.5], [0.5, null]], formato: String });
    expect(d.items.map((i) => i.titulo)).toEqual(['A / A', 'A / B', 'B / A']);
    expect(cuantos(d.svg, /<rect/g)).toBe(3);
  });

  it('escapa los textos', () => {
    const d = pintar({ tipo: 'calor', titulo: 'C', nombres: ['<img src=x onerror=1>'], z: [[1]], formato: String });
    expect(d.svg).not.toContain('<img');
  });
});

describe('leyenda', () => {
  it('solo aparece con más de una serie', () => {
    expect(leyenda(grafico([serie([1])]))).toEqual([]);
    expect(leyenda(grafico([serie([1]), serie([2], { nombre: 'B' })])).map((s) => s.nombre)).toEqual(['A', 'B']);
  });
});
