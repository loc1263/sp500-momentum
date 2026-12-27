// Pruebas de PlotlyChart: dibuja al entrar en pantalla (o de inmediato sin IntersectionObserver), repinta con otros datos o tema y limpia al salir.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-04

import { afterEach, beforeEach, describe, esperar, expect, fijarGlobal, fn, it, montar, restaurarGlobales } from '../pruebas.js';
import { alternarTema, tema } from '../lib/tema.js';
import { PlotlyChart } from './PlotlyChart.js';

const plotly = { react: fn(async () => {}), purge: fn() };
PlotlyChart.cargarPlotly = async () => plotly;

const spec = (y = 1) => ({ data: [{ x: [1], y: [y] }], layout: { title: 'T' } });
let observadores;

class FalsoObservador {
  constructor(cb) {
    this.cb = cb;
    this.disconnect = fn();
    this.observe = fn();
    observadores.push(this);
  }
}

beforeEach(() => {
  observadores = [];
  plotly.react.mockClear();
  plotly.purge.mockClear();
});

afterEach(() => {
  restaurarGlobales();
  document.body.innerHTML = '';
  if (tema.value !== 'light') alternarTema();
  localStorage.removeItem('theme');
});

describe('PlotlyChart sin IntersectionObserver', () => {
  it('dibuja de inmediato con los datos y las opciones del gráfico', async () => {
    fijarGlobal('IntersectionObserver', undefined);
    const w = await montar('plotly-chart', { spec: spec(), alto: 300 });
    const grafico = w.querySelector('.pn-grafico');
    expect(grafico.style.height).toBe('300px');
    expect(plotly.react).toHaveBeenCalledTimes(1);
    const [el, data, layout, opciones] = plotly.react.mock.calls[0];
    expect(el).toBe(grafico);
    expect(data).toEqual(spec().data);
    expect(layout).toBeTruthy();
    expect(opciones).toEqual({ displaylogo: false, responsive: true });
    w.remove();
  });

  it('repinta cuando cambian los datos o el tema y purga al desmontar', async () => {
    fijarGlobal('IntersectionObserver', undefined);
    const w = await montar('plotly-chart', { spec: spec() });
    w.spec = spec(2);
    await esperar();
    expect(plotly.react).toHaveBeenCalledTimes(2);
    alternarTema();
    await esperar();
    expect(plotly.react).toHaveBeenCalledTimes(3);
    w.remove();
    expect(plotly.purge).toHaveBeenCalledTimes(1);
  });

  it('si se desmonta antes de cargar Plotly no dibuja ni purga', async () => {
    fijarGlobal('IntersectionObserver', undefined);
    const w = Object.assign(document.createElement('plotly-chart'), { spec: spec() });
    document.body.append(w);
    // Pintado síncrono: se retira con la carga de Plotly todavía pendiente.
    w.performUpdate();
    w.remove();
    await esperar();
    expect(plotly.react).not.toHaveBeenCalled();
    expect(plotly.purge).not.toHaveBeenCalled();
  });
});

describe('PlotlyChart con IntersectionObserver', () => {
  beforeEach(() => fijarGlobal('IntersectionObserver', FalsoObservador));

  it('no dibuja hasta que el gráfico está por entrar en pantalla', async () => {
    const w = await montar('plotly-chart', { spec: spec() });
    const [obs] = observadores;
    expect(obs.observe).toHaveBeenCalledWith(w.querySelector('.pn-grafico'));
    w.spec = spec(2);
    await esperar();
    expect(plotly.react).not.toHaveBeenCalled();

    obs.cb([{ isIntersecting: false }]);
    await esperar();
    expect(plotly.react).not.toHaveBeenCalled();

    obs.cb([{ isIntersecting: true }]);
    await esperar();
    expect(obs.disconnect).toHaveBeenCalled();
    expect(plotly.react).toHaveBeenCalledTimes(1);
    w.remove();
  });
});
