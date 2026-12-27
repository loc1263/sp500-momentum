// Sectores: señal de rotación mensual y seguimiento de tendencia de los 11 ETF sectoriales SPDR frente al SPY.
// Los datos salen de data/sector.json (topwx sector); los gráficos son SVG que arma lib/sector.js según el ancho disponible.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { html, live, nothing, repeat, unsafeHTML } from '../../vendor/lit.js';
import { pageGate } from '../components/basicos.js';
import { Pagina } from '../controllers/pagina.js';
import { Elemento, definir } from '../lib/elemento.js';
import { htmlLimpio } from '../lib/sanitize.js';
import { PRESETS, colorSector, fecha, filasBarras, filasPeriodo, filasSenal, indiceDesde, lista, refBarras, restar, svgBarras } from '../lib/sector.js';

const grafico = (svg) => unsafeHTML(htmlLimpio(svg));

export class SectorView extends Elemento {
  static properties = {
    ventana: { state: true },
    desde: { state: true },
    ocultos: { attribute: false },
    ancho: { state: true },
  };

  constructor() {
    super();
    this.ventana = 'ret20';
    this.desde = '';
    this.ocultos = new Set();
    this.ancho = 640;
    this.pagina = new Pagina(this, 'sector');
  }

  get datos() {
    return this.pagina.page?.Body ?? null;
  }

  connectedCallback() {
    super.connectedCallback();
    window.addEventListener('resize', this.alCambiarTamano);
  }

  disconnectedCallback() {
    window.removeEventListener('resize', this.alCambiarTamano);
    clearTimeout(this.pendiente);
    this.caja = null;
    super.disconnectedCallback();
  }

  alCambiarTamano = () => {
    clearTimeout(this.pendiente);
    this.pendiente = setTimeout(() => this.medir(), 120);
  };

  medir() {
    if (this.caja?.clientWidth) this.ancho = this.caja.clientWidth;
  }

  willUpdate() {
    if (this.datos && !this.desde) this.desde = restar(this.datos, 1);
  }

  updated() {
    const caja = this.querySelector('.sx-chart');
    if (caja === this.caja) return;
    this.caja = caja;
    this.medir();
  }

  alternar(tk) {
    const s = new Set(this.ocultos);
    if (!s.delete(tk)) s.add(tk);
    this.ocultos = s;
  }

  periodo(i0, color) {
    const D = this.datos;
    const i1 = D.fechas.length - 1;
    const { filas, ref } = filasPeriodo(D, i0, i1, this.ocultos);
    return svgBarras({
      filas,
      ref,
      aria: `Retorno acumulado de cada sector entre ${fecha(D.fechas[i0], true)} y ${fecha(D.fechas[i1], true)}${ref ? `, con el de ${ref.tk}` : ''}`,
      vacio: i1 - i0 < 1 ? 'Elige una fecha anterior al último día con datos.' : 'Activa algún sector en la leyenda.',
      ancho: this.ancho,
      color,
    });
  }

  render() {
    return pageGate(this.pagina, () => (this.datos ? this.contenido(this.datos) : nothing));
  }

  contenido(D) {
    const { ventana, ancho } = this;
    const ult = D.fechas.length - 1;
    const bm = D.bench?.tk ?? 'el benchmark';
    const color = (tk) => colorSector(D.series, tk);
    const dias = ventana === 'ret20' ? '20' : '5';
    const gSenal = svgBarras({ filas: filasSenal(D), aria: `Retorno de ${D.senal.estrategia.replace('retorno de ', '')} de los cinco mejores sectores`, ancho, color });
    const ref = refBarras(D, ventana);
    const gBarras = svgBarras({ filas: filasBarras(D, ventana), ref, aria: `Retorno de cada sector en ${dias} días, con el de hace 20 días y el del ${ref?.tk ?? 'benchmark'}`, ancho, color });
    const botonVentana = (v, t) => html`<button type="button" class="${ventana === v ? 'active' : ''}" aria-pressed=${String(ventana === v)} @click=${() => {
      this.ventana = v;
    }}>${t}</button>`;
    const marcado = (n) => restar(D, n) === this.desde;

    return html`<div id="sx"><p class="muted">Datos al cierre del ${fecha(D.ultima, true)}. Sectores: ${D.sectores.map((s) => s.tk).join(', ')}.</p><section class="sx-card"><h3>Señal de rotación mensual</h3><p class="note">Con datos al cierre de ${D.senal.cierre} (${D.senal.estrategia}). Entran a la cartera los ${D.senal.top} mejores (barras de color); el siguiente queda fuera (barra gris).</p><div class="sx-chart">${grafico(gSenal)}</div><p class="sx-posicion">Posición actual ${lista(D.senal.actual)}: <span class="sx-estado ${D.senal.rotar ? 'rotar' : 'ok'}">${D.senal.rotar ? `ROTAR a ${lista(D.senal.nueva)}` : 'MANTENER'}</span></p><p class="note">Próxima revisión: a partir del ${fecha(D.senal.revision, true)}, cuando haya cerrado ${D.senal.revision_mes}.</p></section><section class="sx-card"><h3>Retorno por sector</h3><p class="note">Retorno de los últimos 5 o 20 días hábiles. Cada sector muestra su retorno de hoy (barra verde o roja), el que tenía hace 20 días, al cierre del ${fecha(D.fechas[ult - 20], true)} (barra gris), y la marca negra del cierre del ${fecha(D.referencia, true)} (hace 5 días). La línea punteada es ${bm}: los sectores que pasan esa línea le ganan al mercado.</p><div class="controls"><div class="seg" role="group" aria-label="Ventana del retorno">${botonVentana('ret20', '20 días')}${botonVentana('ret5', '5 días')}</div></div><p class="sx-clave muted"><span><i class="sx-b1"></i>Hoy</span><span><i class="sx-b2"></i>Hace 20 días</span><span><i class="sx-t"></i>Hace 5 días</span>${D.bench
      ? html`<span><i class="sx-p"></i>${D.bench.tk} (hoy)</span>`
      : nothing}</p><div class="sx-chart">${grafico(gBarras)}</div></section><section class="sx-card"><h3>Última semana</h3><p class="note">Retorno acumulado de cada sector desde el cierre del ${fecha(D.fechas[ult - 5], true)} (5 días hábiles). La línea punteada es ${bm} en el mismo período.</p><div class="sx-chart">${grafico(this.periodo(ult - 5, color))}</div></section><section class="sx-card"><h3>Desde una fecha</h3><p class="note">Retorno acumulado de cada sector desde el primer día con datos a partir de la fecha elegida hasta el ${fecha(D.ultima, true)}. La línea punteada es ${bm} en el mismo período.</p><div class="controls"><label>Desde<input type="date" min=${D.fechas[0]} max=${D.fechas[ult - 1]} .value=${live(this.desde)} @input=${(e) => {
      this.desde = e.target.value;
    }}></label><div class="seg" role="group" aria-label="Atajos de fecha">${PRESETS.map(
      ([t, n]) => html`<button type="button" class="${marcado(n) ? 'active' : ''}" aria-pressed=${String(marcado(n))} @click=${() => {
        this.desde = restar(D, n);
      }}>${t}</button>`,
    )}</div></div><div class="sx-chart">${grafico(this.periodo(indiceDesde(D.fechas, this.desde), color))}</div></section><div class="sx-leyenda" role="group" aria-label="Sectores visibles en los gráficos de la última semana y desde una fecha">${repeat(
      D.series,
      (s) => s.tk,
      (s) => html`<button type="button" aria-pressed=${String(!this.ocultos.has(s.tk))} @click=${() => this.alternar(s.tk)}><i .style=${`background: ${color(s.tk)}`}></i>${s.tk} · ${s.nombre}</button>`,
    )}</div>${D.omitidos?.length ? html`<p class="muted">Sin historia suficiente: ${D.omitidos.join(', ')}.</p>` : nothing}</div>`;
  }
}
definir('vista-sector', SectorView);
