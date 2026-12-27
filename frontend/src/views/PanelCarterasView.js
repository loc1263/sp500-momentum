// Carteras de gestores conocidos según sus formularios 13F: resumen, consenso y movimientos del trimestre.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { html, nothing } from '../../vendor/lit.js';
import '../components/PanelTable.js';
import { pageGate, panelSeccion } from '../components/basicos.js';
import { Pagina } from '../controllers/pagina.js';
import { Elemento, definir } from '../lib/elemento.js';
import { columnasGestores, columnasMovimientos13f, columnasRepetidas } from '../lib/panel.js';

const tabla = (columnas, filas, descargable = '') =>
  html`<panel-table .columnas=${columnas} .filas=${filas} .descargable=${descargable}></panel-table>`;

function contenido(B) {
  const atrasados = B.gestores.filter((g) => !g.vigente);
  return html`<div id="pn-carteras"><p class="muted">Formularios 13F · último trimestre reportado ${B.ultimo_periodo}</p>${
    panelSeccion({ titulo: 'Qué es y cómo leerlo' }, html`<p>Los gestores institucionales con más de US$100 millones en acciones de EE. UU. informan a la SEC sus posiciones cada trimestre (formulario 13F), hasta 45 días después del cierre. Aquí se muestran los de ${B.gestores.length} gestores conocidos, con los últimos 8 trimestres.</p><div class="best"><b>Limitaciones.</b> Es una foto trimestral con hasta 45 días de retraso: no se ve qué se compró o vendió dentro del trimestre ni a qué precio. Incluye solo acciones de EE. UU. (y algunas ETF y opciones): no hay posiciones cortas, efectivo, bonos ni empresas no cotizadas, por lo que no es la cartera completa (Berkshire, por ejemplo, tiene mucho más en efectivo y en negocios propios). El enlace con las empresas del S&amp;P 500 se hace por nombre y puede fallar en algunos casos. No es una recomendación de inversión.</div>`)}${
    panelSeccion(
      { titulo: 'Gestores', nota: 'Pulsa un nombre para ver su cartera. «En S&P 500» es el porcentaje del valor reportado que corresponde a empresas del índice.' },
      html`${tabla(columnasGestores, B.gestores, 'carteras-gestores.csv')}${atrasados.length
        ? html`<p class="muted pn-nota-sec">Con 13F atrasado (no cuentan en el consenso): ${atrasados.map((g) => `${g.persona} (${g.ultimo_periodo})`).join(', ')}. Puede que hayan dejado de presentarlo o que lo presenten con otra entidad.</p>`
        : nothing}`,
    )}${
    panelSeccion(
      { titulo: 'Las más repetidas', nota: `Empresas que tienen al menos dos de los ${B.vigentes} gestores con 13F vigente, ordenadas por cantidad de gestores y valor.` },
      tabla(columnasRepetidas, B.repetidas, 'carteras-repetidas.csv'),
    )}${
    panelSeccion(
      { titulo: 'Compras del último trimestre', nota: 'Posiciones nuevas o aumentadas por la mayor cantidad de gestores (ajustadas por splits cuando la empresa es del S&P 500).' },
      tabla(columnasMovimientos13f, B.compras),
    )}${
    panelSeccion({ titulo: 'Ventas del último trimestre', nota: 'Posiciones reducidas o vendidas por completo por la mayor cantidad de gestores.' }, tabla(columnasMovimientos13f, B.ventas))}</div>`;
}

export class PanelCarterasView extends Elemento {
  constructor() {
    super();
    this.pagina = new Pagina(this, 'panel-carteras');
  }

  render() {
    return pageGate(this.pagina, (page) => (page.Body ? contenido(page.Body) : nothing));
  }
}
definir('vista-panel-carteras', PanelCarterasView);
