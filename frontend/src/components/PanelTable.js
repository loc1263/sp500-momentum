// Tabla del Panel SP500: orden por columna, paginación opcional, enlaces a las fichas y descarga a CSV de todas las filas filtradas.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { html, nothing } from '../../vendor/lit.js';
import { ColumnasEstables } from '../controllers/columnas.js';
import { Elemento, definir } from '../lib/elemento.js';
import { aCSV, descargarCSV, ordenarFilas, textoCelda } from '../lib/panel.js';
import { irA, paginar } from '../lib/table.js';
import { pager } from './basicos.js';

export class PanelTable extends Elemento {
  static properties = {
    columnas: { attribute: false },
    filas: { attribute: false },
    ordenable: { attribute: false },
    // Nombre del archivo CSV; con él se muestra el botón de descarga.
    descargable: { attribute: false },
    // Vista de tarjetas en móvil: un código por columna ('t' título, 'p' principal, '' se ve al expandir).
    tarjetas: { attribute: false },
    // Filas por página; 0 las muestra todas.
    porPagina: { attribute: false },
    orden: { state: true },
    pagina: { state: true },
    abierta: { state: true },
  };

  constructor() {
    super();
    Object.assign(this, { columnas: [], filas: [], ordenable: true, descargable: '', tarjetas: [], porPagina: 0, orden: { i: -1, dir: 1 }, pagina: 0, abierta: null });
    new ColumnasEstables(this, () => (this.porPagina ? [this.querySelector('table')] : []));
  }

  willUpdate(cambios) {
    if (cambios.has('columnas') || cambios.has('filas') || cambios.has('orden')) {
      const { i, dir } = this.orden;
      this.visibles = i < 0 ? this.filas : ordenarFilas(this.filas, this.columnas[i], dir);
      this.pagina = 0;
    }
    if (this.porPagina && cambios.has('pagina')) this.abierta = null;
  }

  ordenarPor(i) {
    if (this.ordenable === false) return;
    this.orden = { i, dir: this.orden.i === i ? -this.orden.dir : 1 };
  }

  alternar(e, k) {
    if (this.tarjetas?.length && !e.target.closest('a, button')) this.abierta = this.abierta === k ? null : k;
  }

  encabezado(c, i) {
    const ordenable = this.ordenable !== false;
    const { i: actual, dir } = this.orden;
    return html`<th class=${c.alinea === 'l' ? '' : 'r'} aria-sort=${ordenable ? (actual === i ? (dir > 0 ? 'ascending' : 'descending') : 'none') : nothing}>${ordenable
      ? html`<button type="button" class="sort" @click=${() => this.ordenarPor(i)}>${c.titulo} <span class="arrow">${actual === i ? (dir > 0 ? '▲' : '▼') : ''}</span></button>`
      : c.titulo}</th>`;
  }

  celda(c, f, i) {
    const tarjeta = this.tarjetas?.[i];
    const clase = [c.alinea === 'l' ? '' : 'r', c.recortar ? 'name' : '', c.clase?.(f) ?? '', tarjeta === 't' && 'tit', tarjeta === 'p' && 'pri']
      .filter(Boolean)
      .join(' ');
    const href = c.enlace && c.enlace(f);
    return html`<td class=${clase} data-label=${c.titulo ?? nothing} title=${c.recortar ? (textoCelda(c, f) ?? nothing) : nothing}>${href
      ? html`<a href=${href}>${textoCelda(c, f)}</a>`
      : textoCelda(c, f)}</td>`;
  }

  render() {
    const { columnas, visibles, porPagina } = this;
    const { page, rows } = porPagina ? paginar(visibles, this.pagina, porPagina) : { page: 0, rows: visibles };
    const descargar = () => descargarCSV(this.descargable, aCSV(columnas, visibles));
    return html`<div class="pn-tabla">${this.descargable
      ? html`<div class="pn-barra"><button type="button" class="btn" @click=${descargar}>Descargar CSV</button></div>`
      : nothing}<div class=${this.tarjetas?.length ? 'wrap tarjetas' : 'wrap'}><table><thead><tr>${columnas.map((c, i) => this.encabezado(c, i))}</tr></thead><tbody>${rows.map(
      (f, k) => html`<tr class=${this.abierta === k ? 'abierta' : ''} @click=${(e) => this.alternar(e, k)}>${columnas.map((c, i) => this.celda(c, f, i))}</tr>`,
    )}${visibles.length ? nothing : html`<tr class="empty"><td colspan=${columnas.length} class="muted">Sin filas.</td></tr>`}</tbody></table></div>${porPagina
      ? pager({ page, size: porPagina, total: visibles.length, alIr: (go) => (this.pagina = irA(go, page, visibles.length, porPagina)) })
      : nothing}</div>`;
  }
}
definir('panel-table', PanelTable);
