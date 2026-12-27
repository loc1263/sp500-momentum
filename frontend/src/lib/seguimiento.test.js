// Pruebas del gráfico de seguimiento: dos series con las mismas fechas.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-19

import { describe, expect, it } from '../pruebas.js';
import { curvaSeguimiento } from './seguimiento.js';

describe('curvaSeguimiento', () => {
  it('arma la cartera y el SPY sobre las mismas fechas', () => {
    const g = curvaSeguimiento({ Dates: ['2026-12-18', '2026-12-21'], Portfolio: [100, 101.5], Spy: [100, 100.4] });
    expect(g.x).toEqual(['2026-12-18', '2026-12-21']);
    expect(g.paneles[0].series.map((s) => [s.nombre, s.y])).toEqual([['Cartera', [100, 101.5]], ['SPY', [100, 100.4]]]);
    expect(g.paneles[0].titulo).toContain('base 100');
  });
});
