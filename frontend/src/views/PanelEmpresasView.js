// Lista de todas las empresas del S&P 500, con búsqueda por texto y filtro por sector. Un símbolo abre su ficha.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { html, live, nothing } from '../../vendor/lit.js';
import { BASE } from '../lib/base.js';
import '../components/PanelTable.js';
import { opciones, pageGate, panelSeccion } from '../components/basicos.js';
import { Pagina } from '../controllers/pagina.js';
import { ParamUrl } from '../controllers/url.js';
import { Elemento, definir } from '../lib/elemento.js';
import { columnasEmpresas } from '../lib/panel.js';

const datosCompletos = `${BASE}panel/empresas.json`;

export class PanelEmpresasView extends Elemento {
  constructor() {
    super();
    this.pagina = new Pagina(this, 'panel-empresas');
    this.q = new ParamUrl(this, 'q');
    this.sector = new ParamUrl(this, 'sector');
  }

  willUpdate() {
    const B = this.pagina.state === 'ready' ? this.pagina.page.Body : null;
    const q = this.q.value;
    const sector = this.sector.value;
    if (!B || (B === this.cuerpo && q === this.texto && sector === this.elegido)) return;
    Object.assign(this, { cuerpo: B, texto: q, elegido: sector });
    // Búsqueda por símbolo o nombre, sin distinguir mayúsculas.
    const t = q.trim().toLowerCase();
    this.filas = B.filas.filter((f) => (!t || f.simbolo.toLowerCase().includes(t) || f.nombre.toLowerCase().includes(t)) && (!sector || f.sector === sector));
  }

  contenido(B) {
    return html`<div id="pn-empresas"><p class="muted">${B.filas.length} empresas del S&amp;P 500 · pulsa un símbolo para abrir su ficha</p>${
      panelSeccion(
        { titulo: 'Datos completos', nota: 'Todas las empresas con sus métricas de valoración, calidad, riesgo y retorno, tal como las calcula el backend.' },
        html`<a class="btn" href=${datosCompletos} download="empresas.json">Descargar empresas.json</a>`,
      )}${
      panelSeccion({ titulo: 'Buscar' }, html`<div class="controls"><label class="grow">Símbolo o nombre <input type="search" placeholder="Símbolo o nombre…" autocomplete="off" .value=${live(this.q.value)} @input=${(e) => (this.q.value = e.target.value)}></label><label>Sector <select @change=${(e) => (this.sector.value = e.target.value)}>${
        opciones([['', 'Todos los sectores'], ...B.sectores.map((s) => [s, s])], this.sector.value)
      }</select></label><span class="muted pn-cuenta">${this.filas.length} empresas</span></div><panel-table .columnas=${columnasEmpresas} .filas=${this.filas} .descargable=${'empresas.csv'} .porPagina=${25}></panel-table>`)}</div>`;
  }

  render() {
    return pageGate(this.pagina, (page) => (page.Body ? this.contenido(page.Body) : nothing));
  }
}
definir('vista-panel-empresas', PanelEmpresasView);
