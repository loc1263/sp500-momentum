// Tabla genérica con filtros (select, casilla, búsqueda), orden por columna, vistas de columnas y paginación.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

// Las filas vienen inline (rows, de data/<página>.json) o de un JSON compacto (src, public/tablas/); solo se pinta la página actual.
// rows, src, cols e initial se leen una sola vez: con otros datos hay que crear otra tabla.

import { html, nothing } from '../../vendor/lit.js';
import { ColumnasEstables } from '../controllers/columnas.js';
import { fijarQuery } from '../controllers/url.js';
import { destino } from '../lib/destino.js';
import { Elemento, definir } from '../lib/elemento.js';
import { fetchJSON } from '../lib/fetch-json.js';
import { router } from '../lib/router.js';
import { enVista, filaCompacta, filaInline, filtrarOrdenar, irA, paginar } from '../lib/table.js';
import { pager } from './basicos.js';
import { celda, encabezado } from './celdas.js';

const POR_DEFECTO = {
  rows: () => [], src: () => '', cols: () => [], pageSize: () => 12, initial: () => ({}), emptyText: () => '', colspan: () => 1,
  tarjetas: () => [], etiquetas: () => [], urlKey: () => '',
};

export class DataTable extends Elemento {
  static properties = {
    rows: { attribute: false },
    src: { attribute: false },
    cols: { attribute: false },
    pageSize: { attribute: false },
    // Valores iniciales de los controles: { filters: { clave: valor }, bools: { clave: bool }, view }.
    initial: { attribute: false },
    emptyText: { attribute: false },
    colspan: { attribute: false },
    // Vista de tarjetas en móvil: un código por columna ('t' título, 'p' principal, '' se ve al expandir) y sus etiquetas.
    tarjetas: { attribute: false },
    etiquetas: { attribute: false },
    // Con una clave, filtros, búsqueda, vista, orden y página viajan en la dirección (?<clave>_q=…).
    urlKey: { attribute: false },
    head: { attribute: false },
    headExtra: { attribute: false },
    // (t) => plantilla, con t = { state, count, alCambiar }.
    controles: { attribute: false },
  };

  constructor() {
    super();
    for (const [k, v] of Object.entries(POR_DEFECTO)) this[k] = v();
    new ColumnasEstables(this, () => [this.querySelector('[data-table] > .wrap > table')]);
  }

  iniciar() {
    for (const [k, v] of Object.entries(POR_DEFECTO)) if (this[k] === undefined) this[k] = v();
    const origen = (this.origen = this.initial);
    this.initialIdx = this.cols.findIndex((c) => c.Initial);
    this.initialDesc = this.initialIdx >= 0 && this.cols[this.initialIdx].Initial === 'desc';
    this.estado = {
      page: 0,
      filters: { ...origen.filters },
      bools: { ...origen.bools },
      search: '',
      view: origen.view ?? null,
      sort: this.initialIdx >= 0 ? this.initialIdx : null,
      desc: this.initialDesc,
      original: true,
    };
    if (this.urlKey) this.leerUrl();
    // La referencia es anterior al ajuste por vista: si este cambia el orden leído, la dirección se corrige.
    this.firma = this.firmar();
    this.paginaPrevia = this.estado.page;
    this.abierta = null;
    this.ajustarOrden();
    this.cargando = !!this.src;
    this.fallo = false;
    this.filas = this.src ? [] : (this.rows ?? []).map(filaInline);
    if (this.src) this.cargar();
  }

  leerUrl() {
    const state = this.estado;
    const { query } = router.ruta.value;
    const g = (n) => (typeof query[`${this.urlKey}_${n}`] === 'string' ? query[`${this.urlKey}_${n}`] : null);
    for (const n of Object.keys(state.filters)) state.filters[n] = g(`f_${n}`) ?? state.filters[n];
    for (const n of Object.keys(state.bools)) if (g(`b_${n}`) !== null) state.bools[n] = g(`b_${n}`) === '1';
    state.search = g('q') ?? state.search;
    state.view = g('v') ?? state.view;
    const o = g('o') === null ? NaN : Number(g('o'));
    if (Number.isInteger(o) && this.cols[o]) {
      state.sort = o;
      state.desc = g('d') === '1';
      state.original = this.esOriginal(o);
    }
    const p = Number(g('p'));
    if (Number.isInteger(p) && p > 1) state.page = p - 1;
  }

  // Solo viaja lo que difiere del estado inicial.
  escribirUrl() {
    const { estado: state, origen, urlKey: k } = this;
    const c = {};
    const poner = (n, v, def) => (c[`${k}_${n}`] = v === def ? null : v);
    for (const [n, v] of Object.entries(state.filters)) poner(`f_${n}`, v, origen.filters?.[n] ?? '');
    for (const [n, v] of Object.entries(state.bools)) poner(`b_${n}`, v ? '1' : '0', origen.bools?.[n] ? '1' : '0');
    poner('q', state.search, '');
    poner('v', state.view, origen.view ?? null);
    const cambiado = state.sort !== null && (state.sort !== this.initialIdx || state.desc !== this.initialDesc);
    c[`${k}_o`] = cambiado ? String(state.sort) : null;
    c[`${k}_d`] = cambiado && state.desc ? '1' : null;
    c[`${k}_p`] = state.page > 0 ? String(state.page + 1) : null;
    fijarQuery(c);
  }

  firmar() {
    const { filters, bools, search, view, sort, desc, page } = this.estado;
    return JSON.stringify([filters, bools, search, view, sort, desc, page]);
  }

  async cargar() {
    this.cargando = true;
    this.fallo = false;
    this.requestUpdate();
    const d = await fetchJSON(this.src);
    this.cargando = false;
    this.fallo = !d;
    if (d) this.filas = d.rows.map(filaCompacta);
    this.requestUpdate();
  }

  esOriginal(i) {
    return this.initialIdx >= 0 && i === this.initialIdx && (this.estado.desc ? 'desc' : 'asc') === this.cols[this.initialIdx].Initial;
  }

  oculta(views) {
    return !enVista(views, this.estado.view);
  }

  // Si la columna ordenada se oculta en la vista elegida, se vuelve al orden de origen.
  ajustarOrden() {
    const state = this.estado;
    const c = this.cols[state.sort];
    if (c && this.oculta(c.Views)) {
      state.sort = this.initialIdx >= 0 ? this.initialIdx : null;
      state.desc = this.initialDesc;
      state.original = true;
    }
  }

  // Manejador del evento de un control: campo es 'filters' o 'bools' (con su clave), 'search' o 'view'.
  alCambiar = (campo, clave) => (e) => {
    const el = e.target;
    const valor = el.type === 'checkbox' ? el.checked : el.value;
    const state = this.estado;
    const destinoValor = clave === undefined ? state : state[campo];
    const nombre = clave ?? campo;
    if (destinoValor[nombre] === valor) return;
    destinoValor[nombre] = valor;
    state.page = 0;
    if (campo === 'view') this.ajustarOrden();
    this.requestUpdate();
  };

  ordenar(i) {
    const state = this.estado;
    if (state.sort === i) state.desc = !state.desc;
    else {
      state.sort = i;
      state.desc = this.cols[i].Dir === 'desc';
    }
    state.original = this.esOriginal(i);
    state.page = 0;
    this.requestUpdate();
  }

  ir(go) {
    this.estado.page = irA(go, this.estado.page, this.lista.length, this.pageSize);
    this.requestUpdate();
  }

  clic(e, fila, i) {
    if (this.tarjetas.length && !e.target.closest('a, button')) {
      this.abierta = this.abierta === i ? null : i;
      this.requestUpdate();
    }
    if (!fila.href || e.target.closest('a')) return;
    const to = destino(fila.href);
    if (to) router.push(to);
    else location.href = fila.href;
  }

  willUpdate() {
    if (!this.estado) this.iniciar();
    const state = this.estado;
    const clave = JSON.stringify([state.filters, state.bools, state.search, state.sort, state.desc, state.original, this.cols.map((c) => c.Num)]);
    if (clave !== this.claveLista || this.filas !== this.filasLista) {
      this.claveLista = clave;
      this.filasLista = this.filas;
      const tipos = this.cols.map((c) => (c.Num ? 'num' : 'text'));
      this.lista = filtrarOrdenar(this.filas, { ...state, q: state.search.trim().toLowerCase() }, tipos);
    }
    const actual = paginar(this.lista, state.page, this.pageSize);
    // La página pedida por la dirección se respeta mientras no haya datos: solo se acota cuando la lista o la página cambian.
    const previa = this.base;
    if (previa && (previa[0] !== this.lista || previa[1] !== state.page || previa[2] !== this.pageSize)) state.page = actual.page;
    this.base = [this.lista, state.page, this.pageSize];
    this.actual = actual;
    if (state.page !== this.paginaPrevia) {
      this.paginaPrevia = state.page;
      this.abierta = null;
    }
    const firma = this.firmar();
    if (firma !== this.firma) {
      this.firma = firma;
      // Una tabla ya retirada no debe tocar la dirección de la página siguiente.
      if (this.urlKey && this.isConnected) this.escribirUrl();
    }
  }

  cuerpoVacio() {
    if (this.cargando) {
      return html`<span class="sr">Cargando…</span>${[1, 2, 3, 4].map(() => html`<span class="sk sk-fila"></span>`)}`;
    }
    const mensaje = this.fallo ? 'No se pudieron cargar los datos de la tabla.' : this.emptyText;
    const reintentar = (e) => {
      e.stopPropagation();
      this.cargar();
    };
    return html`${mensaje} ${this.fallo ? html`<button class="btn" type="button" @click=${reintentar}>Reintentar</button>` : nothing}`;
  }

  render() {
    const { estado: state, lista, actual } = this;
    const count = this.cargando ? '' : `${lista.length} de ${this.filas.length}`;
    const etiqueta = (j) => this.etiquetas[j] ?? this.cols[j]?.Label ?? '';
    const encabezados = () => [
      this.cols.map((c, i) => encabezado(c, { sorted: state.sort === i, desc: state.desc, hidden: this.oculta(c.Views), alOrdenar: () => this.ordenar(i) })),
      this.headExtra ?? nothing,
    ];
    return html`<div data-table data-page-size=${this.pageSize} data-src=${this.src || nothing}>${this.controles
      ? this.controles({ state, count, alCambiar: this.alCambiar })
      : nothing}<div class=${this.tarjetas.length ? 'wrap tarjetas' : 'wrap'}><table><thead class=${this.cargando ? 'sin-datos' : ''}><tr>${this.head ?? encabezados()}</tr></thead><tbody>${actual.rows.map(
      (r, i) => html`<tr data-row class=${[r.cls, this.abierta === i && 'abierta'].filter(Boolean).join(' ')} data-href=${r.href || nothing} @click=${(e) => this.clic(e, r, i)}>${r.cells.map(
        (c, j) => celda(c, { hidden: this.oculta(c.views), etiqueta: etiqueta(j), tarjeta: this.tarjetas[j] }),
      )}</tr>`,
    )}${this.emptyText
      ? html`<tr class="empty" ?hidden=${!this.cargando && !this.fallo && lista.length > 0}><td colspan=${this.colspan} class="muted">${this.cuerpoVacio()}</td></tr>`
      : nothing}</tbody></table></div>${pager({ page: actual.page, size: this.pageSize, total: lista.length, alIr: (go) => this.ir(go) })}</div>`;
  }
}
definir('data-table', DataTable);
