// Panel SP500: resumen de los datos, accesos a los análisis y las 10 empresas con mejor puntaje. Los datos salen de data/panel.json
// (topwx panel + topwx site).
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { html, nothing } from '../../vendor/lit.js';
import '../components/PanelTable.js';
import { pageGate, panelCards, panelSeccion } from '../components/basicos.js';
import { Pagina } from '../controllers/pagina.js';
import { Elemento, definir } from '../lib/elemento.js';
import { columnasScreening } from '../lib/panel.js';

const accesos = [
  ['panel-screening.html', 'Screening · Calidad y valor', 'Ranking de las empresas por calidad del negocio y valoración, dentro de su sector.'],
  ['panel-riesgo.html', 'Riesgo y retorno', 'Retorno, volatilidad, Sharpe, caídas y correlaciones entre sectores.'],
  ['panel-empresas.html', 'Empresas', 'Todas las empresas con su ficha: valoración, calidad, precio y fundamentales.'],
  ['panel-carteras.html', 'Carteras de gestores', 'Posiciones de gestores conocidos según sus formularios 13F.'],
];

const tabla = (filas) => html`<panel-table .columnas=${columnasScreening} .filas=${filas} .ordenable=${false}></panel-table>`;

const resumen = (B) => html`<div id="pn-resumen"><p class="muted">Datos al ${B.fecha_datos}. Herramienta de apoyo al análisis, no una recomendación de inversión.</p>${
  panelSeccion({ titulo: 'Resumen' }, panelCards([
    { etiqueta: 'Empresas', valor: String(B.empresas), nota: 'del índice S&P 500' },
    { etiqueta: 'Con puntaje', valor: String(B.con_puntaje), nota: `calidad y valor calculables; ${B.empresas - B.con_puntaje} sin puntaje` },
    { etiqueta: 'Sectores', valor: String(B.sectores), nota: 'clasificación GICS' },
    { etiqueta: 'Sesiones', valor: String(B.sesiones), nota: `${B.desde} a ${B.fecha_datos}` },
  ]))}${
  panelSeccion({ titulo: 'Análisis' }, html`<div class="pn-accesos">${accesos.map(
    ([href, titulo, texto]) => html`<a class="pn-acceso" href=${href}><strong>${titulo}</strong><span>${texto}</span></a>`,
  )}</div>`)}${
  panelSeccion({ titulo: 'Mejor puntaje', nota: 'Las 10 empresas con mejor combinación de calidad y valor frente a su sector, sin contar las de datos extremos.' }, tabla(B.top))}${
  B.revisar.length
    ? panelSeccion({ titulo: 'Por revisar', nota: 'Tendrían lugar en el ranking, pero algún dato es extremo (ROE, crecimiento, FCF o P/E fuera de lo habitual). Se comprueban antes de incluirlas.' }, tabla(B.revisar))
    : nothing}${
  B.sin_puntaje.length
    ? panelSeccion({ titulo: `Sin puntaje (${B.sin_puntaje.length})` }, html`<ul>${B.sin_puntaje.map((e) => html`<li><b>${e.simbolo}</b>: ${e.motivo}</li>`)}</ul>`)
    : nothing}<p class="muted">Precios: Yahoo Finance. Fundamentales: SEC (formularios 10-K y 10-Q). Sectores: clasificación GICS.</p></div>`;

export class PanelView extends Elemento {
  constructor() {
    super();
    this.pagina = new Pagina(this, 'panel');
  }

  render() {
    return pageGate(this.pagina, (page) => (page.Body ? resumen(page.Body) : nothing));
  }
}
definir('vista-panel', PanelView);
