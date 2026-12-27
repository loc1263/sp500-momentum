// Gráfico interactivo de Plotly: la biblioteca se baja solo cuando un gráfico está por entrar en pantalla y los colores salen del tema del sitio.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { html } from '../../vendor/lit.js';
import { Elemento, definir } from '../lib/elemento.js';
import { layoutFinal } from '../lib/panel-graficos.js';
import { tema } from '../lib/tema.js';

// Una sola descarga de Plotly para todos los gráficos de la sesión.
let carga = null;
const cargarPlotly = () => (carga ??= import('../../vendor/plotly-cartesian.min.cjs').then((m) => m.default ?? m));

const colores = () => {
  const css = getComputedStyle(document.documentElement);
  const texto = css.getPropertyValue('--fg').trim() || '#1f2933';
  const rejilla = css.getPropertyValue('--line').trim() || '#dde3ea';
  return { texto, rejilla };
};

export class PlotlyChart extends Elemento {
  static cargarPlotly = cargarPlotly;

  static properties = { spec: { attribute: false }, alto: { attribute: false } };

  constructor() {
    super();
    this.alto = 420;
    this.plotly = null;
    this.dibujado = false;
  }

  connectedCallback() {
    super.connectedCallback();
    this.quitar = tema.suscribir(() => this.dibujado && this.dibujar());
    if (this.hasUpdated) this.vigilar();
  }

  disconnectedCallback() {
    super.disconnectedCallback();
    this.quitar();
    this.observador?.disconnect();
    if (this.plotly && this.div) this.plotly.purge(this.div);
    this.dibujado = false;
  }

  get div() {
    return this.querySelector(':scope > .pn-grafico');
  }

  firstUpdated() {
    if (this.isConnected) this.vigilar();
  }

  updated(cambios) {
    // El alto va por el estilo del elemento para no pisar los estilos que agrega Plotly.
    if (cambios.has('alto')) this.div.style.height = `${this.alto ?? 420}px`;
    if (cambios.has('spec') && this.dibujado) this.dibujar();
  }

  vigilar() {
    if (typeof IntersectionObserver === 'undefined') return void this.dibujar();
    this.observador = new IntersectionObserver(
      (entradas) => {
        if (entradas.some((e) => e.isIntersecting)) {
          this.observador.disconnect();
          this.dibujar();
        }
      },
      { rootMargin: '300px' },
    );
    this.observador.observe(this.div);
  }

  async dibujar() {
    const el = this.div;
    if (!el || !this.isConnected) return;
    this.plotly ??= await PlotlyChart.cargarPlotly();
    if (!this.isConnected) return;
    const layout = layoutFinal(this.spec.layout, el.clientWidth, colores());
    await this.plotly.react(el, this.spec.data, layout, { displaylogo: false, responsive: true });
    this.dibujado = true;
  }

  render() {
    return html`<div class="pn-grafico"></div>`;
  }
}
definir('plotly-chart', PlotlyChart);
