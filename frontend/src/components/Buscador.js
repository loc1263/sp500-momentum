// Búsqueda global (botón y atajos «/» y Ctrl+K): secciones, empresas del S&P 500 y gestores 13F. Los índices se bajan al abrirla por primera vez.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { html, live, nothing, repeat } from '../../vendor/lit.js';
import { shell } from '../controllers/pagina.js';
import { buscar, crearIndice } from '../lib/buscar.js';
import { destino } from '../lib/destino.js';
import { Elemento, definir } from '../lib/elemento.js';
import { Observa } from '../lib/estado.js';
import { fetchJSON } from '../lib/fetch-json.js';
import { router } from '../lib/router.js';

const ETIQUETA = { seccion: 'Secciones', empresa: 'Empresas', gestor: 'Gestores' };

export class Buscador extends Elemento {
  static properties = { abierto: { state: true }, q: { state: true }, activo: { state: true }, extra: { state: true } };

  constructor() {
    super();
    Object.assign(this, { abierto: false, q: '', activo: 0, extra: { empresas: [], gestores: [] }, cargado: false, previo: null, resultados: [] });
    new Observa(this, shell);
  }

  connectedCallback() {
    super.connectedCallback();
    document.addEventListener('keydown', this.teclaGlobal);
  }

  disconnectedCallback() {
    super.disconnectedCallback();
    document.removeEventListener('keydown', this.teclaGlobal);
  }

  willUpdate() {
    const grupos = shell.value?.Groups ?? [];
    if (grupos !== this.grupos || this.extra !== this.indexado) {
      this.grupos = grupos;
      this.indexado = this.extra;
      this.indice = crearIndice({ grupos, ...this.extra });
    }
    this.resultados = buscar(this.indice, this.q);
  }

  async cargar() {
    if (this.cargado) return;
    this.cargado = true;
    const [e, g] = await Promise.all([fetchJSON('data/panel-empresas.json'), fetchJSON('data/panel-carteras.json')]);
    this.extra = { empresas: e?.Body?.filas ?? [], gestores: g?.Body?.gestores ?? [] };
    if (!e && !g) this.cargado = false;
  }

  async abrir() {
    this.previo = document.activeElement;
    this.abierto = true;
    this.q = '';
    this.activo = 0;
    this.cargar();
    await this.updateComplete;
    this.querySelector('input[role=combobox]')?.focus();
  }

  cerrar() {
    if (!this.abierto) return;
    this.abierto = false;
    this.previo?.focus?.();
  }

  ir(r) {
    const to = destino(r.href);
    this.cerrar();
    if (to) router.push(to);
  }

  teclaEntrada(e) {
    // La lista se recalcula al repintar: una tecla puede llegar antes.
    const resultados = buscar(this.indice, this.q);
    const n = resultados.length;
    if (e.key === 'ArrowDown' && n) this.activo = (this.activo + 1) % n;
    else if (e.key === 'ArrowUp' && n) this.activo = (this.activo - 1 + n) % n;
    else if (e.key === 'Enter' && resultados[this.activo]) this.ir(resultados[this.activo]);
    else return;
    e.preventDefault();
  }

  teclaGlobal = (e) => {
    const t = e.target;
    const escribiendo = t && (t.isContentEditable || ['INPUT', 'TEXTAREA', 'SELECT'].includes(t.tagName));
    if ((e.key === 'k' || e.key === 'K') && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      this.abrir();
    } else if (e.key === '/' && !escribiendo && !e.ctrlKey && !e.metaKey && !e.altKey) {
      e.preventDefault();
      this.abrir();
    } else if (e.key === 'Escape') this.cerrar();
  };

  opcion(r, i) {
    const grupo = i === 0 || this.resultados[i - 1].tipo !== r.tipo;
    return html`${grupo ? html`<li class="bus-grupo" role="presentation">${ETIQUETA[r.tipo]}</li>` : nothing}<li id=${`bus-${i}`} role="option" aria-selected=${String(i === this.activo)} class=${i === this.activo
      ? 'act'
      : ''} @mousemove=${() => (this.activo = i)} @click=${() => this.ir(r)}><strong>${r.titulo}</strong> <span class="muted">${r.detalle}</span></li>`;
  }

  dialogo() {
    const { q, activo, resultados } = this;
    const escribir = (e) => {
      this.q = e.target.value;
      this.activo = 0;
    };
    return html`<div class="bus-fondo" @mousedown=${(e) => e.target === e.currentTarget && this.cerrar()}><div class="bus" role="dialog" aria-modal="true" aria-label="Buscar en el sitio"><input type="search" role="combobox" aria-expanded="true" aria-controls="bus-lista" aria-activedescendant=${resultados.length
      ? `bus-${activo}`
      : nothing} placeholder="Empresa, gestor o sección…" autocomplete="off" .value=${live(q)} @input=${escribir} @keydown=${this.teclaEntrada}><ul id="bus-lista" role="listbox">${repeat(
      resultados,
      (r) => r.href,
      (r, i) => this.opcion(r, i),
    )}</ul>${q && !resultados.length ? html`<p class="muted bus-vacio">Sin resultados para «${q}».</p>` : nothing}</div></div>`;
  }

  render() {
    return html`<button class="btn buscar" type="button" aria-haspopup="dialog" title="Buscar (/ o Ctrl+K)" @click=${this.abrir}>Buscar <kbd aria-hidden="true">/</kbd></button>${this.abierto
      ? this.dialogo()
      : nothing}`;
  }
}
definir('buscador-global', Buscador);
