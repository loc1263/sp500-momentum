// Visor de acciones y ETFs: pestañas y encabezados vienen en la página; cada sección baja visor/<sección>.json, filtra, ordena y pinta solo la página actual.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { html, live, nothing, repeat } from '../../vendor/lit.js';
import { pageGate, pager } from '../components/basicos.js';
import { ColumnasEstables } from '../controllers/columnas.js';
import { Pagina } from '../controllers/pagina.js';
import { Elemento, definir } from '../lib/elemento.js';
import { fetchJSON } from '../lib/fetch-json.js';
import { safeUrl } from '../lib/safe.js';
import { PAGE_SIZE, filterColumns, filterRows, hasFilter, sortRows, toCsv } from '../lib/visor.js';

export class VisorView extends Elemento {
  static properties = {
    section: { state: true },
    query: { state: true },
    filters: { state: true },
    sortIndex: { state: true },
    descending: { state: true },
    page: { state: true },
    marked: { state: true },
    cargadas: { state: true },
    fallidas: { state: true },
  };

  constructor() {
    super();
    this.pagina = new Pagina(this, 'visor');
    new ColumnasEstables(this, () => this.querySelectorAll('table'));
    Object.assign(this, { section: 0, query: '', filters: {}, sortIndex: null, descending: true, page: 0, marked: null });
    // Datos de cada sección ya bajada (id → { cols, text, search, rows, cells, index }); cada sección baja su JSON la primera vez que se ve.
    this.cargadas = {};
    this.fallidas = {};
    this.filas = [];
  }

  get secciones() {
    return this.pagina.page?.Body?.Sections ?? [];
  }

  get actual() {
    return this.secciones[this.section];
  }

  get datos() {
    return this.actual ? this.cargadas[this.actual.ID] : undefined;
  }

  get paginaActual() {
    return Math.min(this.page, Math.max(1, Math.ceil(this.filas.length / PAGE_SIZE)) - 1);
  }

  willUpdate() {
    // La primera sección se baja apenas la página está lista.
    if (this.pagina.page !== this.paginaPrevia) {
      this.paginaPrevia = this.pagina.page;
      if (this.actual) this.asegurar(this.actual);
    }
    // Filtrar y ordenar cientos de filas solo cuando cambia algo que las afecta.
    const entradas = [this.datos, this.query, this.filters, this.sortIndex, this.descending];
    if (!this.entradas || entradas.some((v, i) => v !== this.entradas[i])) {
      this.entradas = entradas;
      const d = this.datos;
      this.filas = d ? sortRows(filterColumns(d, filterRows(d, this.query), this.filters), this.sortIndex, this.descending) : [];
    }
  }

  async asegurar(sec) {
    if (this.cargadas[sec.ID]) return;
    const d = await fetchJSON(`visor/${sec.ID}.json`);
    if (!d) {
      this.fallidas = { ...this.fallidas, [sec.ID]: true };
      return;
    }
    const { [sec.ID]: _, ...fallidas } = this.fallidas;
    this.fallidas = fallidas;
    this.cargadas = { ...this.cargadas, [sec.ID]: { ...d, index: new Map(d.rows.map((r, i) => [r, i])) } };
  }

  elegir(i) {
    Object.assign(this, { section: i, sortIndex: null, page: 0, filters: {} });
    this.asegurar(this.secciones[i]);
  }

  ordenar(i) {
    if (this.sortIndex === i) this.descending = !this.descending;
    else {
      this.sortIndex = i;
      this.descending = !this.datos?.text[i];
    }
    this.page = 0;
  }

  filtrar(col, key, valor) {
    this.filters = { ...this.filters, [col]: { ...this.filters[col], [key]: valor } };
    this.page = 0;
  }

  valorFiltro(col, key) {
    return this.filters[col]?.[key] ?? '';
  }

  buscar(e) {
    this.query = e.target.value;
    this.page = 0;
  }

  limpiar() {
    this.filters = {};
    this.page = 0;
  }

  ir(go) {
    const ultima = Math.max(0, Math.ceil(this.filas.length / PAGE_SIZE) - 1);
    this.page = { first: 0, prev: this.paginaActual - 1, next: this.paginaActual + 1, last: ultima }[go];
  }

  marcada(i) {
    return !!this.marked && this.marked.section === this.actual.ID && this.marked.index === i;
  }

  marcar(e, i) {
    if (e.target.closest('a')) return;
    this.marked = this.marcada(i) ? null : { section: this.actual.ID, index: i };
  }

  descargar() {
    const url = URL.createObjectURL(new Blob([toCsv(this.datos, this.filas)], { type: 'text/csv;charset=utf-8' }));
    const a = document.createElement('a');
    a.href = url;
    a.download = `visor_${this.actual.ID}_${this.pagina.page.Body.Date}.csv`;
    a.click();
    URL.revokeObjectURL(url);
  }

  pestana(s, i) {
    const activa = i === this.section;
    return html`<button type="button" role="tab" data-sec=${s.ID} aria-selected=${String(activa)} data-count=${s.Count} class=${activa ? 'active' : nothing} @click=${() => this.elegir(i)}>${s.Label} (<span class="n">${
      activa && this.datos ? this.filas.length : s.Count
    }</span>)</button>`;
  }

  filtro(c) {
    const etiqueta = `Filtrar ${c.Label}`;
    if (c.Kind === 'select') {
      const eq = this.valorFiltro(c.Name, 'eq');
      return html`<select data-col=${c.Name} data-key="eq" aria-label=${etiqueta} @change=${(e) => this.filtrar(c.Name, 'eq', e.target.value)}><option value="" .selected=${eq === ''}>Todos</option><option value="SUPERA" .selected=${eq === 'SUPERA'}>SUPERA</option><option value="NO SUPERA" .selected=${eq === 'NO SUPERA'}>NO SUPERA</option></select>`;
    }
    const entrada = (e, key) => this.filtrar(c.Name, key, e.target.value);
    if (c.Kind === 'text') {
      return html`<input type="search" .value=${live(this.valorFiltro(c.Name, 'text'))} data-col=${c.Name} data-key="text" aria-label=${etiqueta} placeholder="Filtrar" @input=${(e) => entrada(e, 'text')}>`;
    }
    const limite = (key, nombre) =>
      html`<input type="number" step="any" .value=${live(this.valorFiltro(c.Name, key))} data-col=${c.Name} data-key=${key} aria-label=${`${c.Label} ${nombre}`} placeholder=${nombre} @input=${(e) => entrada(e, key)}>`;
    return html`<span class="range-in">${limite('min', 'mín')}${limite('max', 'máx')}</span>`;
  }

  fila(datos, r) {
    const n = datos.index.get(r);
    return html`<tr data-i=${n} class=${this.marcada(n) ? 'marked' : nothing} @click=${(e) => this.marcar(e, n)}>${datos.cells[n].map(
      (c) => html`<td class=${c.c || nothing} title=${c.n || nothing}>${
        c.h
          ? html`<a href=${safeUrl(c.h)} target="_blank" rel="noopener noreferrer" title=${`Ver ${c.t} en stockanalysis.com`}><strong>${c.t}</strong></a>`
          : c.t
      }</td>`,
    )}</tr>`;
  }

  tabla(s, i, mensaje) {
    const activa = i === this.section;
    const datos = activa ? this.datos : undefined;
    const pagina = this.paginaActual;
    const columna = (c) => (c.Text ? nothing : 'r');
    return html`<div class="wrap" data-sec=${s.ID} style=${activa ? nothing : 'display: none;'}><table><thead class=${this.cargadas[s.ID] ? nothing : 'sin-datos'}><tr>${repeat(
      s.Cols,
      (c) => c.Name,
      (c, j) => {
        const orden = activa && this.sortIndex === j;
        return html`<th class=${columna(c)} aria-sort=${orden ? (this.descending ? 'descending' : 'ascending') : 'none'}><button type="button" class="sort" data-col=${j} @click=${() => this.ordenar(j)}>${c.Label}<span class="arrow">${
          orden ? (this.descending ? ' ▼' : ' ▲') : ''
        }</span></button></th>`;
      },
    )}</tr><tr class="filters">${repeat(
      s.Cols,
      (c) => c.Name,
      (c) => html`<th class=${columna(c)}>${this.filtro(c)}</th>`,
    )}</tr></thead><tbody>${
      datos
        ? repeat(
            this.filas.slice(pagina * PAGE_SIZE, (pagina + 1) * PAGE_SIZE),
            (r) => datos.index.get(r),
            (r) => this.fila(datos, r),
          )
        : nothing
    }<tr class="empty" ?hidden=${!!datos && this.filas.length > 0}><td colspan=${s.Cols.length} class="muted">${activa ? mensaje : 'Cargando…'}</td></tr></tbody></table></div>`;
  }

  contenido(page) {
    const nFiltros = Object.values(this.filters).filter(hasFilter).length;
    const mensaje = this.datos
      ? 'Ningún instrumento coincide con la búsqueda.'
      : this.fallidas[this.actual?.ID]
        ? 'No se pudieron cargar los datos del Visor.'
        : 'Cargando…';
    return html`<div id="visor" data-date=${page.Body.Date}><div class="controls"><div class="seg" role="tablist" aria-label="Tipo de instrumento">${repeat(
      this.secciones,
      (s) => s.ID,
      (s, i) => this.pestana(s, i),
    )}</div><label class="grow">Buscar <input id="q" type="search" placeholder="Ticker, nombre, sector o categoría; varios con comas" .value=${live(this.query)} @input=${this.buscar}></label><button id="clear" type="button" class="btn" ?hidden=${nFiltros === 0} @click=${this.limpiar}>Limpiar filtros (<span id="clear-n">${nFiltros}</span>)</button><button id="csv" type="button" class="btn" ?disabled=${this.filas.length === 0} @click=${this.descargar}>Descargar CSV</button></div><details id="visor-ayuda" class="more"><summary>Cómo leer la tabla</summary><ul><li><b>Cálculo:</b> rendimientos acumulados (1 mes = 21 ruedas). Sharpe, beta y volatilidad a 3 años, contra SPY.</li><li><b>Rendimientos:</b> verde si son positivos, rojo si son negativos.</li><li><b>Otras celdas en verde:</b><ul><li>Sharpe &gt; 1</li><li>Caída máxima ≥ −25%</li><li>Distancia al máximo de 52 semanas ≥ −10%</li><li>Dividendo ≥ 2%</li><li>TER ≤ 0,20% (solo ETFs)</li></ul></li><li><b>«Verdes»:</b> cantidad de celdas verdes de la fila.</li><li><b>Uso:</b> clic en un encabezado para ordenar; filtros debajo de cada uno; clic en una fila para marcarla o desmarcarla.</li></ul></details><details id="visor-ayuda-50" class="more"><summary>Más de 50 años: qué incluye</summary><ul><li><b>Empresas:</b> acciones de EE. UU. de empresas fundadas hace más de 50 años.</li><li><b>Año de fundación:</b> sale del resumen de Yahoo. Si no aparece ahí, la empresa no se incluye.</li><li><b>Rendimientos:</b> por año calendario completo, de cierre de diciembre a cierre de diciembre.</li><li><b>A 5 años:</b> el acumulado y el anualizado componen esos cinco rendimientos anuales.</li></ul></details>${repeat(
      this.secciones,
      (s) => s.ID,
      (s, i) => this.tabla(s, i, mensaje),
    )}${pager({ id: 'pager', page: this.paginaActual, size: PAGE_SIZE, total: this.filas.length, alIr: (go) => this.ir(go) })}</div>`;
  }

  render() {
    return pageGate(this.pagina, (page) => this.contenido(page));
  }
}
definir('vista-visor', VisorView);
