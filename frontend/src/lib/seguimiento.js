// Gráfico de la cartera de seguimiento del momentum contra el SPY, ambos en base 100 el día de inicio.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-19

import { num } from './panel.js';

export function curvaSeguimiento(curva) {
  const serie = (nombre, y, color) => ({ nombre, color, y, forma: 'linea' });
  return {
    tipo: 'series',
    aria: 'Cartera de seguimiento y SPY, en base 100 al inicio',
    escala: 'tiempo',
    x: curva.Dates,
    paneles: [{ titulo: 'Valor (base 100 al inicio)', formato: (v) => num(v, 1), series: [serie('Cartera', curva.Portfolio, 'var(--s1)'), serie('SPY', curva.Spy, 'var(--muted)')] }],
  };
}
