// Tabla completa del evaluador: las mismas columnas y filas del Excel, con color por nivel y los encabezados destacados en verde.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { html, live, nothing, repeat } from '../../vendor/lit.js';
import { Elemento, definir } from '../lib/elemento.js';
import { fetchJSON } from '../lib/fetch-json.js';
import { pager } from './basicos.js';

const SIZE = 25;
const NIVELES = [['good', 'Bien'], ['warn', 'Atención'], ['bad', 'Alerta'], ['none', 'Sin color']];

export class EvaluadorCompleto extends Elemento {
  static properties = {
    datos: { state: true },
    cargado: { state: true },
    busqueda: { state: true },
    pagina: { state: true },
    // Filtro de color por columna (índice → good, warn, bad o none); solo se ofrece en las columnas que traen colores.
    colores: { state: true },
  };

  constructor() {
    super();
    Object.assign(this, { datos: null, cargado: false, busqueda: '', pagina: 0, colores: {} });
  }

  async firstUpdated() {
    const datos = await fetchJSON('tablas/evaluador-completo.json');
    this.datos = datos;
    this.cargado = true;
  }

  willUpdate(cambios) {
    if (cambios.has('datos')) this.conColor = (this.datos?.head ?? []).map((_, i) => this.datos.rows.some((r) => r[i].k));
    if (cambios.has('datos') || cambios.has('busqueda') || cambios.has('colores')) {
      const q = this.busqueda.trim().toLowerCase();
      const activos = Object.entries(this.colores).filter(([, v]) => v);
      this.filas = (this.datos?.rows ?? []).filter(
        (r) => (!q || `${r[0].t} ${r[1].t}`.toLowerCase().includes(q)) && activos.every(([i, v]) => (r[i].k || 'none') === v),
      );
    }
  }

  updated() {
    // Sin elección el selector queda en blanco, no en «Todos».
    for (const s of this.querySelectorAll('select[data-color-filter]')) {
      const v = this.colores[s.dataset.colorFilter];
      if (v === undefined) s.selectedIndex = -1;
      else s.value = v;
    }
  }

  buscar(e) {
    this.busqueda = e.target.value;
    this.pagina = 0;
  }

  filtrar(i, e) {
    this.colores = { ...this.colores, [i]: e.target.value };
    this.pagina = 0;
  }

  limpiar() {
    this.busqueda = '';
    this.colores = {};
    this.pagina = 0;
  }

  ir(d) {
    const ultima = Math.max(0, Math.ceil(this.filas.length / SIZE) - 1);
    this.pagina = { first: 0, prev: Math.max(0, this.pagina - 1), next: Math.min(ultima, this.pagina + 1), last: ultima }[d];
  }

  render() {
    const { datos, filas, pagina } = this;
    if (!datos) return this.cargado ? html`<p class="muted">No se pudo cargar la tabla completa.</p>` : nothing;
    const visibles = filas.slice(pagina * SIZE, (pagina + 1) * SIZE);
    const hayFiltros = this.busqueda !== '' || Object.values(this.colores).some(Boolean);
    return html`<section class="completa" aria-labelledby="completa-titulo"><h2 id="completa-titulo">Tabla completa</h2><p class="muted">Las mismas empresas y métricas del Excel, con el color de su nivel. Los encabezados en verde marcan las columnas clave.</p><div class="controls"><label class="grow">Buscar <input type="search" data-completa-search placeholder="Ticker o nombre" .value=${live(this.busqueda)} @input=${this.buscar}></label><button type="button" class="btn" data-completa-clear ?disabled=${!hayFiltros} @click=${this.limpiar}>Limpiar filtros</button></div><div class="scroll"><table><thead><tr>${datos.head.map(
      (h) => html`<th class=${h.g ? 'verde' : ''}>${h.t}</th>`,
    )}</tr><tr class="filtros">${datos.head.map(
      (h, i) => html`<th>${this.conColor[i]
        ? html`<select aria-label=${`Filtrar ${h.t} por color`} data-color-filter=${i} @change=${(e) => this.filtrar(i, e)}><option value="">Todos</option>${NIVELES.map(
          ([v, l]) => html`<option value=${v}>${l}</option>`,
        )}</select>`
        : nothing}</th>`,
    )}</tr></thead><tbody>${repeat(
      visibles,
      (r) => r[0].t,
      (r) => html`<tr data-completa-row>${r.map((c) => html`<td class=${[c.k, c.n && 'r'].filter(Boolean).join(' ')}>${c.t}</td>`)}</tr>`,
    )}${visibles.length ? nothing : html`<tr><td colspan=${datos.head.length} class="muted">Ninguna empresa coincide con la búsqueda.</td></tr>`}</tbody></table></div>${pager({
      page: pagina, size: SIZE, total: filas.length, label: 'Paginación de la tabla completa', alIr: (d) => this.ir(d),
    })}</section>`;
  }
}
definir('evaluador-completo', EvaluadorCompleto);
