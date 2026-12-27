// Pruebas de panel.js y panel-graficos.js: formatos, columnas, orden, CSV, claves de detalle y especificaciones de los gráficos.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-03

import { describe, expect, it } from '../pruebas.js';
import { caidaDesdeMaximo, colorSector, correlacionSectores, cuantil, dispersionCalidadValor, dispersionRiesgo, evolucionPesos, historialCartera, margenes, mercadoIndice, perfilSector, precioCaida, resultadosTrimestre, solidez, topPosiciones } from './panel-graficos.js';
import { aCSV, claveHash, columnasEmpresas, columnasGestores, columnasPosiciones, columnasScreening, cambioTexto, hrefCartera, hrefFicha, mult, num, ordenarFilas, pct, puntos, textoCelda, usd } from './panel.js';

describe('formatos', () => {
  it('usa coma decimal y guion para los datos ausentes', () => {
    expect(num(1234.5)).toBe('1.234,50');
    expect(pct(0.1234)).toBe('12,3%');
    expect(pct(0.5, 0)).toBe('50%');
    expect(mult(12.34)).toBe('12,3x');
    expect(puntos(79.6)).toBe('80');
    expect([num(null), pct(undefined), mult(null), usd(null), puntos(null)]).toEqual(['–', '–', '–', '–', '–']);
  });

  it('abrevia los montos en millones, miles de millones y billones', () => {
    expect(usd(1.5e12)).toBe('$1,5T');
    expect(usd(2.25e9)).toBe('$2,3B');
    expect(usd(4.2e6)).toBe('$4,2M');
    expect(usd(950)).toBe('$950');
    expect(usd(-3e9)).toBe('$-3,0B');
  });
});

describe('direcciones de detalle', () => {
  it('arma los hrefs y la clave de cada archivo', () => {
    expect(hrefFicha('BRK.B')).toBe('panel-ficha.html#BRK.B');
    expect(hrefCartera('warren-buffett')).toBe('panel-cartera.html#warren-buffett');
    expect(claveHash('#aapl')).toBe('AAPL');
    expect(claveHash('#brk.b')).toBe('BRK.B');
    expect(claveHash('#a%2Fb c')).toBe('A_B_C');
    expect(claveHash('#Warren-Buffett', false)).toBe('warren-buffett');
    expect(claveHash('')).toBe('');
  });
});

describe('columnas y tablas', () => {
  const fila = { rank: 1, simbolo: 'AAPL', nombre: 'Apple', sector: 'Tech', capitalizacion: 3e12, calidad: 80.4, valor: 40, puntaje: 60.2, roe: 1.5, alertas: ['ROE > 100%', 'precio desactualizado'] };

  it('muestra el texto de cada celda y enlaza al símbolo', () => {
    const por = Object.fromEntries(columnasScreening.map((c) => [c.titulo, c]));
    expect(textoCelda(por['Cap.'], fila)).toBe('$3,0T');
    expect(textoCelda(por.ROE, fila)).toBe('150,0%');
    expect(textoCelda(por.Revisar, fila)).toBe('ROE > 100% · precio desactualizado');
    expect(textoCelda(por['P/E'], fila)).toBe('–');
    expect(por.Símbolo.enlace(fila)).toBe('panel-ficha.html#AAPL');
    expect(columnasEmpresas.length > 10).toBeTruthy();
  });

  it('ordena números como números y texto sin distinguir mayúsculas, con los ausentes al final', () => {
    const filas = [{ v: 10 }, { v: null }, { v: 2 }, { v: 33 }];
    const c = { valor: (f) => f.v };
    expect(ordenarFilas(filas, c, 1).map((f) => f.v)).toEqual([2, 10, 33, null]);
    expect(ordenarFilas(filas, c, -1).map((f) => f.v)).toEqual([33, 10, 2, null]);
    const t = { valor: (f) => f.t };
    expect(ordenarFilas([{ t: 'b' }, { t: 'A' }, { t: 'c' }], t).map((f) => f.t)).toEqual(['A', 'b', 'c']);
  });

  it('exporta el CSV con el texto visible, comillas y BOM', () => {
    const cols = [{ titulo: 'Nombre', valor: (f) => f.n }, { titulo: 'Valor', valor: (f) => f.v, formato: (v) => num(v) }];
    const csv = aCSV(cols, [{ n: 'Alfa, "A"', v: 1.5 }, { n: 'Beta', v: null }]);
    expect(csv).toBe('﻿Nombre,Valor\r\n"Alfa, ""A""","1,50"\r\nBeta,–\r\n');
  });

  it('describe el cambio de una posición', () => {
    expect(cambioTexto({ estado: 'nueva' })).toBe('Nueva');
    expect(cambioTexto({ estado: 'aumentada', variacion: 0.25 })).toBe('▲ 25,0%');
    expect(cambioTexto({ estado: 'reducida', variacion: -0.1 })).toBe('▼ -10,0%');
    expect(cambioTexto({ estado: 'igual' })).toBe('=');
    expect(cambioTexto({ estado: null })).toBe('–');
    const posicion = { emisor: 'Apple', ticker: 'AAPL', peso: 0.1234, valor: 5e9, acciones: 1500, estado: 'aumentada', variacion: 0.5 };
    expect(columnasPosiciones.map((c) => textoCelda(c, posicion))).toEqual(['Apple', 'AAPL', '12,34%', '$5,0B', '1.500', '▲ 50,0%']);
    const gestor = { persona: 'Ana', slug: 'ana', nombre: 'Fondo', ultimo_periodo: '2026-09-30', valor_total: 1e9, n_posiciones: 10, concentracion_top10: 0.5, pct_sp500: 0.9, top: [{ ticker: null, emisor: 'Foo Bar Baz', peso: 0.2 }] };
    expect(columnasGestores[0].enlace(gestor)).toBe('panel-cartera.html#ana');
    expect(textoCelda(columnasGestores[7], gestor)).toBe('Foo Bar 20%');
  });
});

describe('gráficos', () => {
  const sectores = ['Tech', 'Salud'];
  const series = (g) => g.paneles.flatMap((p) => p.series);

  it('asigna un color estable por sector y calcula cuantiles como numpy', () => {
    expect(colorSector('Salud', sectores)).toBe('var(--sx0)');
    expect(colorSector('Tech', sectores)).toBe('var(--sx1)');
    expect(colorSector('X', sectores)).toBe('var(--muted)');
    expect(cuantil([1, 2, 3, 4, 5], 0.5)).toBe(3);
    expect(cuantil([1, 2, 3, 4], 0.25)).toBeCloseTo(1.75);
  });

  it('agrupa por sector la dispersión de calidad y valor', () => {
    const puntos = [{ simbolo: 'A', nombre: 'Alfa', sector: 'Tech', valor: 10, calidad: 90 }, { simbolo: 'B', nombre: 'Beta', sector: 'Salud', valor: 70, calidad: 20 }];
    const g = dispersionCalidadValor(puntos, sectores);
    expect(g.grupos.map((d) => d.nombre)).toEqual(['Tech', 'Salud']);
    expect(g.grupos[0].puntos).toEqual([{ titulo: 'A · Alfa', x: 10, y: 90, detalle: [['Valor', '10'], ['Calidad', '90']] }]);
    expect(g.guias).toEqual({ x: 50, y: 50 });
  });

  it('acota los ejes del riesgo y avisa lo que queda fuera de escala', () => {
    const puntos = Array.from({ length: 100 }, (_, i) => ({ simbolo: `S${i}`, nombre: 'x', sector: 'Tech', vol: 0.2 + i / 1000, cagr: 0.1 + i / 1000, sharpe: 1, max_dd: -0.3 }));
    puntos.push({ simbolo: 'RARA', nombre: 'x', sector: 'Tech', vol: 5, cagr: 10, sharpe: 2, max_dd: -0.9 });
    const g = dispersionRiesgo(puntos, sectores);
    expect(g.nota).toContain('RARA (1.000%; vol. 500%)');
    expect(g.y.rango[1]).toBeLessThan(2);
    expect(g.grupos[0].puntos[0].detalle).toEqual([['Retorno anual', '10,0%'], ['Volatilidad', '20,0%'], ['Sharpe', '1,00'], ['Caída máx.', '-30%']]);
  });

  it('une el índice con su caída y omite las sesiones sin dato', () => {
    const g = mercadoIndice({ referencia: { nombre: 'S&P 500 (^GSPC)' }, fechas: ['a', 'b', 'c'], indice: [100, null, 110], caida: [0, null, -0.05] });
    expect(g.x).toEqual(['a', 'c']);
    expect(series(g).map((s) => s.y)).toEqual([[100, 110], [0, -0.05]]);
    expect(g.paneles[1].formato(-0.05)).toBe('-5%');
  });

  it('calcula la media y la caída desde el máximo del precio, con sesiones sin dato', () => {
    expect(caidaDesdeMaximo([100, 120, 60])).toEqual([0, 0, -0.5]);
    const g = precioCaida({ precio: { cierre: [1, 2, null, 4, null], ajustado: [1, 2, 3, 1.5, null] } }, ['a', 'b', 'c', 'd', 'e'], 2);
    expect(g.x).toEqual(['a', 'b', 'c', 'd']);
    expect(series(g).map((s) => s.y)).toEqual([[1, 2, null, 4], [null, 1.5, null, 3], [0, 0, 0, -0.5]]);
  });

  it('arma el perfil, los fundamentales y la matriz de correlación', () => {
    const p = perfilSector([{ eje: 'Calidad', metrica: 'ROE', percentil: 80 }, { eje: 'Valor', metrica: 'PE', percentil: 30 }]);
    expect(p.filas.map((f) => [f.nombre, f.v, f.etiqueta])).toEqual([['Calidad · ROE', 80, '80'], ['Valor · P/E', 30, '30']]);
    const t = [{ fin: 'x', ingresos_q: 5e9, margen_bruto: 0.5, margen_operativo: null, margen_neto: null, margen_fcf: null, cobertura_intereses: 80, deuda_neta_ebitda: 1, razon_corriente: null }];
    expect(series(margenes(t)).map((d) => d.nombre)).toEqual(['Bruto']);
    expect(series(solidez(t)).find((d) => d.nombre.startsWith('Cobertura')).y).toEqual([50]);
    expect(series(resultadosTrimestre(t)).map((d) => d.y)).toEqual([[5e9], [null]]);
    const c = correlacionSectores({ sectores: ['A', 'B'], matriz: [[1, 0.5], [0.5, null]] });
    expect(c.z[0].map(c.formato)).toEqual(['1,00', '0,50']);
  });

  it('una serie sin datos no cambia el color de las demás', () => {
    const t = [{ fin: 'x', margen_bruto: null, margen_operativo: 0.2, margen_neto: 0.1, margen_fcf: null }];
    expect(series(margenes(t)).map((d) => [d.nombre, d.color])).toEqual([['Operativo', 'var(--s2)'], ['Neto', 'var(--s3)']]);
  });

  it('colorea las posiciones por estado y conserva el nombre completo en la ayuda', () => {
    const g = topPosiciones({ posiciones: [{ ticker: 'AAPL', emisor: 'Apple', peso: 0.5, estado: 'nueva' }, { ticker: null, emisor: 'Otra', peso: 0.1, estado: null }] });
    expect(g.filas.map((f) => f.color)).toEqual(['var(--s1)', '#9db8e8']);
    expect(g.filas[0].ayuda).toEqual({ titulo: 'Apple', filas: [['Peso', '50,00%'], ['Estado', 'nueva']] });
    expect(g.filas[1].nombre).toBe('Otra');
  });

  it('sigue el peso de las mayores posiciones y separa el valor del número de posiciones', () => {
    const c = { periodos: [{ periodo: 'p1', valor_total: 1e9, n_posiciones: 3, posiciones: [{ ticker: 'A', peso: 0.2 }] }, { periodo: 'p2', valor_total: 2e9, n_posiciones: 4, posiciones: [{ ticker: 'B', peso: 0.5 }, { ticker: 'A', peso: 0.4 }] }] };
    expect(series(evolucionPesos(c)).map((s) => [s.nombre, s.y])).toEqual([['B', [0, 50]], ['A', [20, 40]]]);
    expect(historialCartera(c).paneles.map((p) => p.series[0].y)).toEqual([[1, 2], [3, 4]]);
  });
});
