// Pruebas de GraficoSvg: dibujo al tamaño disponible, globo de datos con puntero y teclado, leyenda y cambios de ancho.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { afterEach, clic, describe, esperar, expect, hasta, it, montar as crear, tecla, texto } from '../pruebas.js';
import './GraficoSvg.js';

const serie = (nombre, y) => ({ nombre, color: 'red', y, forma: 'linea' });
const spec = () => ({
  tipo: 'series', aria: 'Dos series', escala: 'tiempo', x: ['2026-12-18', '2026-12-19', '2026-12-20'],
  paneles: [{ titulo: 'T', formato: String, series: [serie('A', [1, 2, 3]), serie('B', [10, 20, 30])] }],
});

let caja;
async function montar(props) {
  caja = document.createElement('div');
  caja.style.width = '600px';
  document.body.append(caja);
  const w = await crear('grafico-svg', props);
  caja.append(w);
  // Los estilos del sitio no se cargan en las pruebas: el área toma aquí su tamaño.
  w.querySelector('.gr-zona').style.cssText = 'position:relative;height:300px';
  await hasta(() => w.medidas?.W === 600 && w.medidas.H === 300);
  await esperar();
  return w;
}
afterEach(() => caja.remove());

const apuntar = async (w, x, y) => {
  const r = w.zona.getBoundingClientRect();
  w.zona.dispatchEvent(new PointerEvent('pointermove', { bubbles: true, clientX: r.left + x, clientY: r.top + y }));
  await esperar();
};
const globo = (w) => w.querySelector('.gr-globo');

describe('GraficoSvg', () => {
  it('dibuja con el alto pedido, la descripción y una leyenda', async () => {
    const w = await montar({ spec: spec(), alto: 300 });
    expect(w.querySelector('.pn-grafico').style.height).toBe('300px');
    expect(w.querySelector('.gr-svg').getAttribute('width')).toBe('600');
    expect(w.zona.getAttribute('aria-label')).toBe('Dos series');
    expect([...w.querySelectorAll('.gr-leyenda button')].map(texto)).toEqual(['A', 'B']);
  });

  it('muestra los datos de la fecha más próxima al puntero y los quita al salir', async () => {
    const w = await montar({ spec: spec() });
    await apuntar(w, 580, 100);
    expect(texto(globo(w).querySelector('strong'))).toBe('2026-12-20');
    expect([...globo(w).querySelectorAll('b')].map(texto)).toEqual(['3', '30']);
    expect(globo(w).getBoundingClientRect().right <= w.zona.getBoundingClientRect().right).toBe(true);
    w.zona.dispatchEvent(new PointerEvent('pointerleave'));
    await esperar();
    expect(globo(w)).toBeNull();
  });

  it('se recorre con el teclado', async () => {
    const w = await montar({ spec: spec() });
    const fecha = () => texto(globo(w)?.querySelector('strong'));
    await tecla(w.zona, 'ArrowRight');
    expect(fecha()).toBe('2026-12-18');
    await tecla(w.zona, 'End');
    await tecla(w.zona, 'ArrowRight');
    expect(fecha()).toBe('2026-12-20');
    await tecla(w.zona, 'ArrowLeft');
    expect(fecha()).toBe('2026-12-19');
    await tecla(w.zona, 'Escape');
    expect(globo(w)).toBeNull();
    expect((await tecla(w.zona, 'Tab')).defaultPrevented).toBe(false);
  });

  it('la leyenda apaga series y al apagar la última vuelven todas', async () => {
    const w = await montar({ spec: spec() });
    const [a, b] = w.querySelectorAll('.gr-leyenda button');
    await clic(a);
    expect(a.getAttribute('aria-pressed')).toBe('false');
    expect(w.dibujo.items[0].filas.map((f) => f.nombre)).toEqual(['B']);
    await clic(b);
    expect(a.getAttribute('aria-pressed')).toBe('true');
    expect(w.dibujo.items[0].filas).toHaveLength(2);
  });

  it('se redibuja con otros datos u otro ancho, y también tras moverlo de lugar', async () => {
    const w = await montar({ spec: spec() });
    w.spec = { ...spec(), x: ['2026-01-01', '2026-01-02', '2026-01-03'] };
    await esperar();
    expect(w.dibujo.items[0].titulo).toBe('2026-01-01');
    caja.style.width = '400px';
    await hasta(() => w.querySelector('.gr-svg').getAttribute('width') === '400');
  });
});
