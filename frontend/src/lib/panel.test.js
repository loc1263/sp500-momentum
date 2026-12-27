// Pruebas de panel.js y panel-graficos.js: formatos, columnas, orden, CSV, claves de detalle y especificaciones de los gráficos.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-03

import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { caidaDesdeMaximo, colorSector, correlacionSectores, cuantil, dispersionCalidadValor, dispersionRiesgo, layoutFinal, margenes, mercadoIndice, mezclar, perfilSector, precioCaida, solidez, topPosiciones } from './panel-graficos.js';
import { aCSV, claveHash, columnasEmpresas, columnasGestores, columnasPosiciones, columnasScreening, cambioTexto, hrefCartera, hrefFicha, mult, num, ordenarFilas, pct, puntos, textoCelda, usd } from './panel.js';

describe('formatos', () => {
  it('usa coma decimal y guion para los datos ausentes', () => {
    assert.equal(num(1234.5), '1.234,50');
    assert.equal(pct(0.1234), '12,3%');
    assert.equal(pct(0.5, 0), '50%');
    assert.equal(mult(12.34), '12,3x');
    assert.equal(puntos(79.6), '80');
    assert.deepStrictEqual([num(null), pct(undefined), mult(null), usd(null), puntos(null)], ['–', '–', '–', '–', '–']);
  });

  it('abrevia los montos en millones, miles de millones y billones', () => {
    assert.equal(usd(1.5e12), '$1,5T');
    assert.equal(usd(2.25e9), '$2,3B');
    assert.equal(usd(4.2e6), '$4,2M');
    assert.equal(usd(950), '$950');
    assert.equal(usd(-3e9), '$-3,0B');
  });
});

describe('direcciones de detalle', () => {
  it('arma los hrefs y la clave de cada archivo', () => {
    assert.equal(hrefFicha('BRK.B'), 'panel-ficha.html#BRK.B');
    assert.equal(hrefCartera('warren-buffett'), 'panel-cartera.html#warren-buffett');
    assert.equal(claveHash('#aapl'), 'AAPL');
    assert.equal(claveHash('#brk.b'), 'BRK.B');
    assert.equal(claveHash('#a%2Fb c'), 'A_B_C');
    assert.equal(claveHash('#Warren-Buffett', false), 'warren-buffett');
    assert.equal(claveHash(''), '');
  });
});

describe('columnas y tablas', () => {
  const fila = { rank: 1, simbolo: 'AAPL', nombre: 'Apple', sector: 'Tech', capitalizacion: 3e12, calidad: 80.4, valor: 40, puntaje: 60.2, roe: 1.5, alertas: ['ROE > 100%', 'precio desactualizado'] };

  it('muestra el texto de cada celda y enlaza al símbolo', () => {
    const por = Object.fromEntries(columnasScreening.map((c) => [c.titulo, c]));
    assert.equal(textoCelda(por['Cap.'], fila), '$3,0T');
    assert.equal(textoCelda(por.ROE, fila), '150,0%');
    assert.equal(textoCelda(por.Revisar, fila), 'ROE > 100% · precio desactualizado');
    assert.equal(textoCelda(por['P/E'], fila), '–');
    assert.equal(por.Símbolo.enlace(fila), 'panel-ficha.html#AAPL');
    assert.ok(columnasEmpresas.length > 10);
  });

  it('ordena números como números y texto sin distinguir mayúsculas, con los ausentes al final', () => {
    const filas = [{ v: 10 }, { v: null }, { v: 2 }, { v: 33 }];
    const c = { valor: (f) => f.v };
    assert.deepStrictEqual(ordenarFilas(filas, c, 1).map((f) => f.v), [2, 10, 33, null]);
    assert.deepStrictEqual(ordenarFilas(filas, c, -1).map((f) => f.v), [33, 10, 2, null]);
    const t = { valor: (f) => f.t };
    assert.deepStrictEqual(ordenarFilas([{ t: 'b' }, { t: 'A' }, { t: 'c' }], t).map((f) => f.t), ['A', 'b', 'c']);
  });

  it('exporta el CSV con el texto visible, comillas y BOM', () => {
    const cols = [{ titulo: 'Nombre', valor: (f) => f.n }, { titulo: 'Valor', valor: (f) => f.v, formato: (v) => num(v) }];
    const csv = aCSV(cols, [{ n: 'Alfa, "A"', v: 1.5 }, { n: 'Beta', v: null }]);
    assert.equal(csv, '﻿Nombre,Valor\r\n"Alfa, ""A""","1,50"\r\nBeta,–\r\n');
  });

  it('describe el cambio de una posición', () => {
    assert.equal(cambioTexto({ estado: 'nueva' }), 'Nueva');
    assert.equal(cambioTexto({ estado: 'aumentada', variacion: 0.25 }), '▲ 25,0%');
    assert.equal(cambioTexto({ estado: 'reducida', variacion: -0.1 }), '▼ -10,0%');
    assert.equal(cambioTexto({ estado: 'igual' }), '=');
    assert.equal(cambioTexto({ estado: null }), '–');
    const posicion = { emisor: 'Apple', ticker: 'AAPL', peso: 0.1234, valor: 5e9, acciones: 1500, estado: 'aumentada', variacion: 0.5 };
    assert.deepStrictEqual(columnasPosiciones.map((c) => textoCelda(c, posicion)), ['Apple', 'AAPL', '12,34%', '$5,0B', '1.500', '▲ 50,0%']);
    const gestor = { persona: 'Ana', slug: 'ana', nombre: 'Fondo', ultimo_periodo: '2026-09-30', valor_total: 1e9, n_posiciones: 10, concentracion_top10: 0.5, pct_sp500: 0.9, top: [{ ticker: null, emisor: 'Foo Bar Baz', peso: 0.2 }] };
    assert.equal(columnasGestores[0].enlace(gestor), 'panel-cartera.html#ana');
    assert.equal(textoCelda(columnasGestores[7], gestor), 'Foo Bar 20%');
  });
});

describe('gráficos', () => {
  const sectores = ['Tech', 'Salud'];

  it('asigna un color estable por sector y calcula cuantiles como numpy', () => {
    assert.equal(colorSector('Salud', sectores), '#88CCEE');
    assert.equal(colorSector('Tech', sectores), '#CC6677');
    assert.equal(colorSector('X', sectores), '#888888');
    assert.equal(cuantil([1, 2, 3, 4, 5], 0.5), 3);
    assert.ok(Math.abs(cuantil([1, 2, 3, 4], 0.25) - 1.75) < 0.005);
  });

  it('dibuja una serie por sector en la dispersión de calidad y valor', () => {
    const puntos = [{ simbolo: 'A', nombre: 'Alfa', sector: 'Tech', valor: 10, calidad: 90 }, { simbolo: 'B', nombre: 'Beta', sector: 'Salud', valor: 70, calidad: 20 }];
    const s = dispersionCalidadValor(puntos, sectores);
    assert.deepStrictEqual(s.data.map((d) => d.name), ['Tech', 'Salud']);
    assert.deepStrictEqual(s.data[0].x, [10]);
    assert.deepStrictEqual(s.data[0].y, [90]);
    assert.equal(s.layout.shapes.length, 2);
  });

  it('acota los ejes del riesgo y avisa lo que queda fuera de escala', () => {
    const puntos = Array.from({ length: 100 }, (_, i) => ({ simbolo: `S${i}`, nombre: 'x', sector: 'Tech', vol: 0.2 + i / 1000, cagr: 0.1 + i / 1000, sharpe: 1, max_dd: -0.3 }));
    puntos.push({ simbolo: 'RARA', nombre: 'x', sector: 'Tech', vol: 5, cagr: 10, sharpe: 2, max_dd: -0.9 });
    const s = dispersionRiesgo(puntos, sectores);
    assert.ok(s.layout.annotations[0].text.includes('RARA'));
    assert.ok(s.layout.yaxis.range[1] < 2);
  });

  it('une el índice con su caída y omite las sesiones sin dato', () => {
    const s = mercadoIndice({ referencia: { nombre: 'S&P 500 (^GSPC)' }, fechas: ['a', 'b', 'c'], indice: [100, null, 110], caida: [0, null, -0.05] });
    assert.deepStrictEqual(s.data[0].x, ['a', 'c']);
    assert.deepStrictEqual(s.data[1].y, [0, -0.05]);
    assert.equal(s.layout.yaxis2.tickformat, '.0%');
  });

  it('calcula la caída desde el máximo del precio', () => {
    assert.deepStrictEqual(caidaDesdeMaximo([100, 120, 60]), [0, 0, -0.5]);
    const f = { precio: { cierre: [1, 2, null, 4], ajustado: [1, 2, 3, 4] } };
    const s = precioCaida(f, ['a', 'b', 'c', 'd'], 2);
    assert.deepStrictEqual(s.data[0].x, ['a', 'b', 'd']);
    assert.deepStrictEqual(s.data[1].y, [null, 1.5, 3]);
    assert.deepStrictEqual(s.data[2].x, ['a', 'b', 'c', 'd']);
  });

  it('arma el perfil, los fundamentales y la matriz de correlación', () => {
    const p = perfilSector([{ eje: 'Calidad', metrica: 'ROE', percentil: 80 }, { eje: 'Valor', metrica: 'PE', percentil: 30 }]);
    assert.deepStrictEqual(p.data[0].y, ['Calidad · ROE', 'Valor · P/E']);
    const t = [{ fin: 'x', margen_bruto: 0.5, margen_operativo: null, margen_neto: null, margen_fcf: null, cobertura_intereses: 80, deuda_neta_ebitda: 1, razon_corriente: null }];
    assert.deepStrictEqual(margenes(t).data.map((d) => d.name), ['Bruto']);
    assert.deepStrictEqual(solidez(t).data.find((d) => d.name.startsWith('Cobertura')).y, [50]);
    const c = correlacionSectores({ sectores: ['A', 'B'], matriz: [[1, 0.5], [0.5, null]] });
    assert.deepStrictEqual(c.data[0].text, [['1.00', '0.50'], ['0.50', '']]);
  });

  it('colorea las posiciones por estado', () => {
    const s = topPosiciones({ posiciones: [{ ticker: 'AAPL', emisor: 'Apple', peso: 0.5, estado: 'nueva' }, { ticker: null, emisor: 'Una empresa con un nombre larguísimo de verdad', peso: 0.1, estado: null }] });
    assert.deepStrictEqual(s.data[0].marker.color, ['#1a56c4', '#9db8e8']);
    assert.equal(s.data[0].y[1].endsWith('…'), true);
  });

  it('mezcla el diseño del gráfico con la base y los colores del tema', () => {
    assert.deepStrictEqual(mezclar({ a: { b: 1, c: 2 } }, { a: { b: 9 } }), { a: { b: 9, c: 2 } });
    const l = layoutFinal({ yaxis: { title: 'Y' }, xaxis2: {} }, 400, { texto: '#fff', rejilla: '#333' });
    assert.equal(l.font.color, '#fff');
    assert.equal(l.font.size, 10);
    assert.equal(l.xaxis.gridcolor, '#333');
    assert.equal(l.yaxis.title, 'Y');
    assert.equal(l.yaxis.gridcolor, '#333');
    assert.equal(l.xaxis2.gridcolor, '#333');
    assert.equal(layoutFinal({}, 900, { texto: '#000', rejilla: '#eee' }).font.size, 12);
  });
});
