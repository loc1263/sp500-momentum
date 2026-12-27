// Gráfico del sitio en SVG: se ajusta al ancho, permite apagar series en la leyenda y muestra los datos con el puntero, el dedo o las flechas.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { html, nothing, svg, unsafeHTML } from '../../vendor/lit.js';
import { Elemento, definir } from '../lib/elemento.js';
import { dibujar, leyenda, masCercano } from '../lib/grafico.js';

const lienzo = document.createElement('canvas').getContext('2d');

export class GraficoSvg extends Elemento {
  static properties = {
    spec: { attribute: false },
    alto: { attribute: false },
    medidas: { state: true },
    ocultas: { state: true },
    elegido: { state: true },
  };

  constructor() {
    super();
    Object.assign(this, { spec: null, alto: 420, medidas: null, ocultas: new Set(), elegido: -1, dibujo: null });
  }

  connectedCallback() {
    super.connectedCallback();
    this.observador = new ResizeObserver(() => this.medir());
    if (this.hasUpdated) this.observador.observe(this.zona);
  }

  disconnectedCallback() {
    super.disconnectedCallback();
    this.observador.disconnect();
  }

  get zona() {
    return this.querySelector('.gr-zona');
  }

  firstUpdated() {
    this.medir();
    if (this.isConnected) this.observador.observe(this.zona);
    // El ancho de los textos cambia cuando termina de bajar la fuente del sitio.
    if (document.fonts.status !== 'loaded') document.fonts.ready.then(() => this.medidas && (this.medidas = { ...this.medidas }));
  }

  medir() {
    const { clientWidth: W, clientHeight: H } = this.zona;
    if (W && H && (W !== this.medidas?.W || H !== this.medidas?.H)) this.medidas = { W, H };
  }

  willUpdate(cambios) {
    if (!['spec', 'medidas', 'ocultas'].some((c) => cambios.has(c))) return;
    this.elegido = -1;
    this.dibujo = null;
    if (!this.spec || !this.medidas) return;
    const { W, H } = this.medidas;
    lienzo.font = `${matchMedia('(max-width: 640px)').matches ? 10 : 12}px ${getComputedStyle(this).fontFamily}`;
    // Con otros datos puede no quedar ninguna serie encendida: entonces se muestran todas.
    const apagadas = leyenda(this.spec).every((s) => this.ocultas.has(s.nombre)) ? new Set() : this.ocultas;
    this.dibujo = dibujar(this.spec, { W, H, medir: (t) => lienzo.measureText(t).width, oculta: (nombre) => apagadas.has(nombre) });
    this.contenido = unsafeHTML(`<svg class="gr-svg" width="${W}" height="${H}" aria-hidden="true">${this.dibujo.svg}</svg>`);
  }

  alternar(nombre) {
    const o = new Set(this.ocultas);
    if (!o.delete(nombre)) o.add(nombre);
    // Apagar la última serie las vuelve a mostrar todas.
    this.ocultas = leyenda(this.spec).every((s) => o.has(s.nombre)) ? new Set() : o;
  }

  apuntar(e) {
    if (!this.dibujo) return;
    const r = this.zona.getBoundingClientRect();
    this.elegido = masCercano(this.dibujo, e.clientX - r.left, e.clientY - r.top);
  }

  tecla(e) {
    const n = this.dibujo?.items.length;
    if (!n) return;
    const i = this.elegido;
    const destino = { ArrowRight: i + 1, ArrowDown: i + 1, ArrowLeft: i < 0 ? n - 1 : i - 1, ArrowUp: i < 0 ? n - 1 : i - 1, Home: 0, End: n - 1, Escape: -1 }[e.key];
    if (destino === undefined) return;
    e.preventDefault();
    this.elegido = destino < 0 ? (e.key === 'Escape' ? -1 : 0) : Math.min(destino, n - 1);
  }

  updated(cambios) {
    if (!cambios.has('elegido') || this.elegido < 0) return;
    // El globo va del lado con más espacio y no sale del gráfico.
    const globo = this.querySelector('.gr-globo');
    const { W, H } = this.medidas;
    const p = this.dibujo.items[this.elegido];
    const x = p.x + 14 + globo.offsetWidth <= W ? p.x + 14 : p.x - 14 - globo.offsetWidth;
    globo.style.left = `${Math.max(0, Math.min(x, W - globo.offsetWidth))}px`;
    globo.style.top = `${Math.max(0, Math.min(p.y - globo.offsetHeight / 2, H - globo.offsetHeight))}px`;
  }

  seleccion() {
    const p = this.dibujo?.items[this.elegido];
    if (!p) return nothing;
    const { W, H } = this.medidas;
    return html`<svg class="gr-svg gr-sobrepuesto" width=${W} height=${H} aria-hidden="true">${
      p.guia ? svg`<line class="gr-mira" x1=${p.x} x2=${p.x} y1=${p.guia[0]} y2=${p.guia[1]}></line>` : nothing}${
      p.caja ? svg`<rect class="gr-caja" x=${p.caja[0]} y=${p.caja[1]} width=${p.caja[2]} height=${p.caja[3]} rx="3"></rect>` : nothing}${
      p.marcas.map((m) => svg`<circle class="gr-punto" cx=${m.x} cy=${m.y} r="5.5" style=${`fill:${m.color}`}></circle>`)
    }</svg><div class="gr-globo"><strong>${p.titulo}</strong>${p.filas.map(
      (f) => html`<div>${f.color ? html`<i style=${`background:${f.color}`}></i>` : nothing}${f.valor === undefined ? nothing : html`<b>${f.valor}</b> `}<span>${f.nombre}</span></div>`,
    )}</div>`;
  }

  render() {
    const { spec } = this;
    const series = spec ? leyenda(spec) : [];
    return html`<div class="pn-grafico gr" style=${`height:${this.alto ?? 420}px`}>${
      spec?.nota ? html`<p class="gr-nota">${spec.nota}</p>` : nothing}${
      series.length
        ? html`<div class="gr-leyenda">${series.map(
            (s) => html`<button type="button" aria-pressed=${!this.ocultas.has(s.nombre)} @click=${() => this.alternar(s.nombre)}><i style=${`background:${s.color}`}></i>${s.nombre}</button>`,
          )}</div>`
        : nothing}${
      spec?.leyenda ? html`<div class="gr-leyenda">${spec.leyenda.map((s) => html`<span><i style=${`background:${s.color}`}></i>${s.nombre}</span>`)}</div>` : nothing
    }<div class="gr-zona" tabindex="0" role="img" aria-label=${spec?.aria ?? nothing} @pointermove=${this.apuntar} @pointerdown=${this.apuntar} @pointerleave=${() => (this.elegido = -1)} @blur=${() => (this.elegido = -1)} @keydown=${this.tecla}>${
      this.dibujo ? this.contenido : nothing}${this.seleccion()}</div></div>`;
  }
}
definir('grafico-svg', GraficoSvg);
