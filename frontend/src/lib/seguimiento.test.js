// Pruebas del gráfico de seguimiento: dos series con las mismas fechas y marcadores cuando hay un solo punto.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-19

import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { curvaSeguimiento } from './seguimiento.js';

describe('curvaSeguimiento', () => {
  it('arma la cartera y el SPY sobre las mismas fechas', () => {
    const s = curvaSeguimiento({ Dates: ['2026-12-18', '2026-12-21'], Portfolio: [100, 101.5], Spy: [100, 100.4] });
    assert.deepStrictEqual(s.data.map((d) => [d.name, d.mode, d.y]), [['Cartera', 'lines', [100, 101.5]], ['SPY', 'lines', [100, 100.4]]]);
    assert.equal(s.data.every((d) => d.x.length === 2), true);
    assert.ok(s.layout.yaxis.title.text.includes('base 100'));
  });

  it('con un solo punto (el primer día) dibuja marcadores', () => {
    const s = curvaSeguimiento({ Dates: ['2026-12-18'], Portfolio: [100], Spy: [100] });
    assert.deepStrictEqual(s.data.map((d) => d.mode), ['markers', 'markers']);
  });
});
