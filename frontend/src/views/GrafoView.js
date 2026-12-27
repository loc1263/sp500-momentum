// Grafo: relaciones entre empresas tecnológicas de EE. UU. (suministra, invierte, compite) dibujadas en un canvas interactivo.
// Los datos salen de public/grafo/grafo.json (lo genera topwx grafo); el panel es de Lit y el dibujo vive en lib/grafo.js.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { html, live, nothing } from '../../vendor/lit.js';
import { Pagina } from '../controllers/pagina.js';
import { Elemento, definir } from '../lib/elemento.js';
import { fetchJSON } from '../lib/fetch-json.js';
import { TIPOS, crearGrafo, infoSectores } from '../lib/grafo.js';
import { safeUrl } from '../lib/safe.js';

const FILTROS = ['vista', 'tipos', 'fuentes', 'sectores', 'umbral', 'marcar'];

const lista = (arr) => (arr.length ? arr.join(', ') : '—');
const recorte = (t) => `“${t.slice(0, 260)}${t.length > 260 ? '…' : ''}”`;
const muestra = (color) => html`<span class="sw" .style=${`background:${color}33;border-color:${color}`}></span>`;

const evidencia = (e) => html`<p><b>${e.de} ${e.flecha ? '→' : '–'} ${e.a}</b> (${e.tipo}, ${e.fuente}${e.confianza == null ? '' : `, confianza ${e.confianza}`}) ${e.doc
  ? html` · <a href=${safeUrl(e.doc.url) ?? nothing} target="_blank" rel="noopener noreferrer">${e.doc.doc} ${e.doc.form} ${e.doc.fecha}</a><br>${recorte(e.doc.frase)}`
  : html` · sin documento de respaldo`}</p>`;

const ficha = (d) => html`<p><b>${d.nombre}</b> (${d.tk})${d.us ? '' : ' · no cotiza en EE. UU.'}<br>${d.sector}</p><p><b>Proveedores:</b> ${lista(d.proveedores)}</p><p><b>Clientes:</b> ${lista(d.clientes)}</p><p><b>Invierte en:</b> ${lista(d.invierte)}</p><p><b>Recibe inversión de:</b> ${lista(d.recibe)}</p><p><b>Competidores:</b> ${lista(d.rivales)}</p><p><b>Acuerdos con:</b> ${lista(d.acuerdos)}</p>${d.cuello
  ? html`<p><b class="cuello">Cuello de botella:</b> ${d.cuello.dep} clientes visibles, ${d.cuello.sinAlt} sin proveedor alternativo en su sector</p>`
  : nothing}${d.evidencias.length ? html`<h3>Evidencia</h3>${d.evidencias.map(evidencia)}` : nothing}`;

export class GrafoView extends Elemento {
  static crearGrafo = crearGrafo;

  static properties = {
    datos: { attribute: false },
    estado: { state: true },
    detalle: { attribute: false },
    vista: { state: true },
    tipos: { attribute: false },
    fuentes: { attribute: false },
    sectores: { attribute: false },
    umbral: { state: true },
    marcar: { state: true },
  };

  constructor() {
    super();
    this.datos = null;
    this.estado = 'Cargando…';
    this.detalle = null;
    this.vista = 'grafo';
    this.tipos = Object.keys(TIPOS);
    this.fuentes = [];
    this.sectores = [];
    this.umbral = 0;
    this.marcar = true;
    this.info = { sectores: [], colorSector: {} };
    this.grafo = null;
    new Pagina(this, 'grafo');
  }

  connectedCallback() {
    super.connectedCallback();
    this.iniciar();
  }

  // Al salir de la vista se cancela la animación y se quitan los listeners del canvas.
  disconnectedCallback() {
    this.vida = null;
    this.grafo?.destruir();
    this.grafo = null;
    super.disconnectedCallback();
  }

  async iniciar() {
    const vida = (this.vida = {});
    const d = await fetchJSON('grafo/grafo.json');
    await this.updateComplete;
    if (vida !== this.vida) return;
    if (!d) {
      this.estado = 'No se pudo cargar grafo/grafo.json. Ejecute topwx grafo y vuelva a armar el sitio.';
      return;
    }
    this.estado = '';
    this.info = infoSectores(d);
    this.datos = d;
    this.fuentes = d.fuentes.filter((f) => f.activa).map((f) => f.id);
    this.sectores = this.info.sectores;
    this.umbral = d.umbral;
    this.grafo = GrafoView.crearGrafo(this.querySelector('#grafo-c'), d, {
      onDetalle: (x) => {
        this.detalle = x;
      },
    });
  }

  opciones() {
    return {
      vista: this.vista, tipos: [...this.tipos], fuentes: [...this.fuentes], sectores: [...this.sectores], umbral: Number(this.umbral), marcar: this.marcar,
    };
  }

  updated(cambios) {
    if (FILTROS.some((k) => cambios.has(k))) this.grafo?.actualizar(this.opciones());
  }

  // Casilla de una lista de filtros: marcar agrega al final, desmarcar quita.
  casilla(campo, valor) {
    return html`<input type="checkbox" value=${valor} .checked=${live(this[campo].includes(valor))} @change=${(e) => {
      this[campo] = e.target.checked ? [...this[campo], valor] : this[campo].filter((x) => x !== valor);
    }}>`;
  }

  radio(valor) {
    return html`<input type="radio" name="vista" value=${valor} .checked=${live(this.vista === valor)} @change=${() => {
      this.vista = valor;
    }}>`;
  }

  nota() {
    const C = this.datos?.cuello;
    return C
      ? `Empresa con al menos ${C.dependientes} clientes visibles, de los cuales al menos ${C.sin_alternativa} ` +
          `(y ${Math.round(C.fraccion * 100)} % o más) no tienen otro proveedor de su mismo sector. Depende de las fuentes activas.`
      : '';
  }

  render() {
    const { datos, info, detalle } = this;
    return html`<div id="grafo" class="grafo"><div class="grafo-lienzo"><canvas id="grafo-c" aria-label="Grafo de relaciones entre empresas"></canvas><p id="grafo-estado" class="grafo-estado muted">${this.estado}</p></div><aside class="grafo-panel"><h3>Vista</h3><label>${this.radio('grafo')} Grafo (enlaces dibujados)</label><label>${this.radio('burbujas')} Burbujas (tamaño = conexiones)</label><label>${this.radio('burbujas3d')} Burbujas 3D</label><h3>Tipo de enlace</h3><div id="grafo-tipos">${Object.entries(TIPOS).map(
      ([k, t]) => html`<label>${this.casilla('tipos', k)} ${muestra(t.color)}${t.txt}</label>`,
    )}</div><h3>Mostrar enlaces de</h3><div id="grafo-fuentes">${(datos?.fuentes ?? []).map(
      (f) => html`<label>${this.casilla('fuentes', f.id)} ${muestra(f.color)}${f.txt}</label>`,
    )}</div><h3>Confianza mínima (10-K y 8-K) <span id="grafo-umbralv" class="muted">${datos ? this.umbral : ''}</span></h3><input id="grafo-umbral" type="range" min="0" max="12" step="1" aria-label="Confianza mínima" .value=${live(String(this.umbral))} @input=${(e) => {
      this.umbral = e.target.value;
    }}><h3>Cuellos de botella</h3><label><input id="grafo-marcar" type="checkbox" .checked=${live(this.marcar)} @change=${(e) => {
      this.marcar = e.target.checked;
    }}> <span class="sw ring"></span>Marcar con anillo rojo</label><p id="grafo-cuellonota" class="nota">${this.nota()}</p><h3>Sector</h3><div id="grafo-sectores">${info.sectores.map(
      (s) => html`<label>${this.casilla('sectores', s)} ${muestra(info.colorSector[s])}${s}</label>`,
    )}</div><h3>Detalle</h3><div id="grafo-detalle">${detalle ? ficha(detalle) : html`<p class="nota">Pasa el cursor sobre una empresa o arrástrala.</p>`}</div><p class="nota">Borde punteado: no cotiza en EE. UU. Los enlaces de 10-K, 13F y 8-K provienen de documentos de la SEC (últimos 3 años); los de «Memoria de Claude» no tienen documento y están apagados por defecto. Las empresas sin enlaces visibles no se dibujan. No es un listado exhaustivo: los informes casi nunca nombran a sus clientes.</p></aside></div>`;
  }
}
definir('vista-grafo', GrafoView);
