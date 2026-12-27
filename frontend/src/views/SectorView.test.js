// Pruebas de SectorView: pinta la señal y los gráficos desde data/sector.json, cambia la ventana, los atajos de fecha y la leyenda.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-03

import { beforeEach, clic, describe, expect, it, montar as montarTag, simularJSON, texto } from '../pruebas.js';
import './SectorView.js';

const fechas = Array.from({ length: 60 }, (_, i) => new Date(Date.UTC(2026, 9, 1 + i)).toISOString().slice(0, 10));
const px = (k) => fechas.map((_, i) => 100 + i * k);
const sector = (tk, nombre, k) => ({ tk, nombre, ret5: k / 10, ret5_ant: 0, ret5_hace20: 0, ret20: k / 5, ret20_ant: 0, ret20_hace20: 0 });

const body = (rotar = false) => ({
  ultima: fechas[59],
  referencia: fechas[54],
  fechas,
  series: [{ tk: 'XLB', nombre: 'Materiales', px: px(1) }, { tk: 'XLE', nombre: 'Energía', px: px(2) }],
  sectores: [sector('XLB', 'Materiales', 1), sector('XLE', 'Energía', 2)],
  bench: { tk: 'SPY', ret5: 0.01, ret20: 0.02, px: px(0.5) },
  senal: {
    estrategia: 'retorno de 12 meses', top: 1, cierre: '2026-11', ranking: [{ tk: 'XLE', ret: 0.4 }, { tk: 'XLB', ret: 0.1 }],
    actual: 'XLE', nueva: rotar ? 'XLB' : 'XLE', rotar, revision: '2027-01-01', revision_mes: 'diciembre de 2026',
  },
  omitidos: ['XLC'],
});

async function montar(b = body()) {
  simularJSON(() => ({ Page: 'sector', Body: b, DocTitle: 'Sectores' }));
  return montarTag('vista-sector');
}

const q = (w, sel) => w.querySelector(sel);
const qq = (w, sel) => [...w.querySelectorAll(sel)];

describe('SectorView', () => {
  beforeEach(() => {
    document.body.replaceChildren();
  });

  it('muestra MANTENER y los cuatro gráficos', async () => {
    const w = await montar();
    expect(texto(q(w, '.sx-estado'))).toBe('MANTENER');
    expect(qq(w, '.sx-chart svg')).toHaveLength(4);
    expect(w.textContent).toContain('Sin historia suficiente: XLC.');
  });

  it('avisa la rotación con la posición nueva', async () => {
    const w = await montar(body(true));
    expect(texto(q(w, '.sx-estado'))).toBe('ROTAR a XLB');
    expect([...q(w, '.sx-estado').classList]).toContain('rotar');
  });

  it('cambia entre 20 y 5 días', async () => {
    const w = await montar();
    const svg = () => qq(w, '.sx-chart svg')[1].outerHTML;
    expect(svg()).toContain('+40.0%');
    await clic(qq(qq(w, '.seg')[0], 'button')[1]);
    expect(svg()).toContain('+20.0%');
    expect(qq(qq(w, '.seg')[0], 'button')[1].getAttribute('aria-pressed')).toBe('true');
  });

  it('el atajo «Todo» marca el primer día y la leyenda oculta un sector', async () => {
    const w = await montar();
    const atajos = qq(qq(w, '.seg')[1], 'button');
    await clic(atajos[atajos.length - 1]);
    expect(q(w, 'input[type=date]').value).toBe(fechas[0]);
    expect(atajos[atajos.length - 1].getAttribute('aria-pressed')).toBe('true');
    const semana = () => qq(w, '.sx-chart svg')[2].outerHTML;
    expect(semana()).toContain('XLE');
    await clic(qq(w, '.sx-leyenda button')[1]);
    expect(semana()).not.toContain('XLE');
    expect(qq(w, '.sx-leyenda button')[1].getAttribute('aria-pressed')).toBe('false');
  });
});
