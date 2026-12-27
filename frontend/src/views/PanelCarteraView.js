// Cartera de un gestor según sus 13F: posiciones, cambios del trimestre y evolución.
// El gestor sale del hash (panel-cartera.html#warren-buffett) y sus datos de panel/carteras/<gestor>.json.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { html, nothing } from '../../vendor/lit.js';
import '../components/PanelTable.js';
import '../components/PlotlyChart.js';
import { migas, pageGate, panelCards, panelSeccion } from '../components/basicos.js';
import { Detalle } from '../controllers/detalle.js';
import { Pagina } from '../controllers/pagina.js';
import { Elemento, definir } from '../lib/elemento.js';
import { fijarMeta } from '../lib/meta.js';
import { evolucionPesos, historialCartera, topPosiciones } from '../lib/panel-graficos.js';
import { claveHash, columnasPosiciones, pct, usd } from '../lib/panel.js';

const MAX_FILAS = 60;

const grafico = (spec, alto) => html`<plotly-chart .spec=${spec} .alto=${alto}></plotly-chart>`;
const tabla = (filas, descargable = '') =>
  html`<panel-table .columnas=${columnasPosiciones} .filas=${filas} .descargable=${descargable}></panel-table>`;

function derivar(c) {
  const actual = c.periodos[c.periodos.length - 1];
  const previo = c.periodos.length > 1 ? c.periodos[c.periodos.length - 2] : null;
  const movimientos = [
    ...actual.posiciones.filter((p) => ['nueva', 'aumentada', 'reducida'].includes(p.estado)),
    ...actual.vendidas.map((v) => ({ ticker: v.ticker, emisor: v.emisor, clases: '', valor: v.valor_anterior, acciones: null, peso: null, estado: null, variacion: null })),
  ];
  return {
    actual,
    previo,
    mayores: actual.posiciones.slice(0, MAX_FILAS),
    movimientos: movimientos.slice(0, 80),
    pctSP500: actual.valor_total ? (actual.valor_sp500 ?? 0) / actual.valor_total : null,
    nuevas: previo ? actual.posiciones.filter((p) => p.estado === 'nueva').length : null,
    gTop: topPosiciones(actual),
    gEvolucion: c.periodos.length > 1 ? evolucionPesos(c) : null,
    gHistorial: c.periodos.length > 1 ? historialCartera(c) : null,
  };
}

export class PanelCarteraView extends Elemento {
  constructor() {
    super();
    this.pagina = new Pagina(this, 'panel-cartera');
    this.detalle = new Detalle(this, { claveDe: (h) => claveHash(h, false), rutaDe: (k) => `panel/carteras/${k}.json` });
  }

  willUpdate() {
    const c = this.detalle.datos;
    if (!c || c === this.cartera) return;
    this.cartera = c;
    this.derivado = derivar(c);
  }

  // El título de la cartera se impone al de la página, llegue esta antes o después.
  updated() {
    const c = this.detalle.datos;
    const { page } = this.pagina;
    if (!c || (c === this.metaCartera && page === this.metaPagina)) return;
    this.metaCartera = c;
    this.metaPagina = page;
    const { persona, nombre } = c.resumen;
    fijarMeta({
      titulo: `${persona} · ${nombre}`,
      descripcion: `Cartera de ${persona} (${nombre}) según sus formularios 13F: posiciones, cambios y evolución.`,
    });
  }

  contenido() {
    const { datos: c, cargado } = this.detalle;
    return html`<div id="pn-cartera"><div class="head">${
      migas([{ texto: 'Panel SP500', to: '/panel.html' }, { texto: 'Carteras 13F', to: '/panel-carteras.html' }, { texto: c?.resumen.persona ?? 'Gestor' }])}${
      c ? nothing : html`<p class="muted">${cargado ? 'No hay datos de ese gestor en el panel.' : 'Cargando…'}</p>`}</div>${
      c ? this.carteraDe(c) : nothing}</div>`;
  }

  carteraDe(c) {
    const { actual, previo, mayores, movimientos, pctSP500, nuevas, gTop, gEvolucion, gHistorial } = this.derivado;
    return html`<div><div class="head"><h3><strong>${c.resumen.persona}</strong> <span class="name">${c.resumen.nombre}</span></h3><p class="muted facts">13F al ${actual.periodo} (presentado el ${actual.presentado}) · CIK ${c.resumen.cik}</p></div>${
      c.vigente
        ? nothing
        : html`<div class="best"><b>13F atrasado.</b> Su último formulario es del ${actual.periodo}; el resto de los gestores llega a ${c.ultimo_periodo_global}. Puede que haya dejado de presentarlo o que lo presente con otra entidad, así que esta cartera puede estar desactualizada.</div>`}${
      panelSeccion({ titulo: 'Resumen' }, panelCards([
        { etiqueta: 'Valor reportado', valor: usd(actual.valor_total), nota: 'solo lo que informa el 13F' },
        { etiqueta: 'Posiciones', valor: String(actual.n_posiciones), nota: actual.n_opciones ? `y ${actual.n_opciones} opciones (no incluidas)` : 'acciones y similares' },
        { etiqueta: 'Mayores 10', valor: pct(c.resumen.concentracion_top10, 0), nota: 'del valor reportado' },
        { etiqueta: 'En el S&P 500', valor: pct(pctSP500, 0), nota: 'empresas del índice' },
        { etiqueta: 'Nuevas', valor: nuevas === null ? '–' : String(nuevas), nota: 'frente al trimestre anterior' },
        { etiqueta: 'Vendidas', valor: previo ? String(actual.vendidas.length) : '–', nota: 'salieron de la cartera' },
      ]))}${
      panelSeccion(
        { titulo: 'Mayores posiciones', nota: 'Peso sobre el valor reportado. Color: azul nueva, verde aumentada, rojo reducida, celeste sin cambio.' },
        grafico(gTop, Math.max(260, 60 + 26 * Math.min(15, actual.posiciones.length))),
      )}${
      panelSeccion(
        {
          titulo: `Posiciones al ${actual.periodo}`,
          nota: `${actual.posiciones.length > MAX_FILAS ? `Se muestran las ${MAX_FILAS} mayores de ${actual.posiciones.length}. ` : ''}Los clics en una empresa del S&P 500 abren su ficha. «Cambio» compara las acciones con el trimestre anterior (con splits ajustados cuando se conocen).`,
        },
        tabla(mayores, `cartera-${c.slug}.csv`),
      )}${
      previo && movimientos.length
        ? panelSeccion(
            { titulo: `Movimientos frente al ${previo.periodo}`, nota: 'Posiciones nuevas, aumentadas o reducidas, y las que salieron de la cartera (con su valor anterior).' },
            tabla(movimientos),
          )
        : nothing}${
      c.periodos.length > 1
        ? html`${panelSeccion(
            { titulo: 'Evolución de las mayores posiciones', nota: 'Peso de las 8 mayores posiciones actuales en cada trimestre.' },
            grafico(gEvolucion, 380),
          )}${panelSeccion({ titulo: 'Valor reportado y número de posiciones' }, grafico(gHistorial, 340))}`
        : nothing}</div>`;
  }

  render() {
    return pageGate(this.pagina, () => this.contenido());
  }
}
definir('vista-panel-cartera', PanelCarteraView);
