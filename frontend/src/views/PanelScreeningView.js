// Screening por calidad y valor: método, dispersión calidad contra valor, ranking global y mejores de cada sector.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { html, nothing, repeat } from '../../vendor/lit.js';
import '../components/PanelTable.js';
import '../components/PlotlyChart.js';
import { pageGate, panelSeccion } from '../components/basicos.js';
import { Pagina } from '../controllers/pagina.js';
import { Elemento, definir } from '../lib/elemento.js';
import { dispersionCalidadValor } from '../lib/panel-graficos.js';
import { columnasScreening } from '../lib/panel.js';

// Tarjetas en móvil: título con símbolo y empresa; #, Calidad, Valor y Puntaje a la vista; el resto al expandir.
const tarjetas = ['p', 't', 't', '', '', 'p', 'p', 'p', '', '', '', '', '', '', '', ''];
const porcentaje = (x) => `${Math.round(x * 100)}%`;

const tabla = (filas, descargable = '') =>
  html`<panel-table .columnas=${columnasScreening} .filas=${filas} .tarjetas=${tarjetas} .descargable=${descargable}></panel-table>`;

export class PanelScreeningView extends Elemento {
  constructor() {
    super();
    this.pagina = new Pagina(this, 'panel-screening');
  }

  willUpdate() {
    const B = this.pagina.state === 'ready' ? this.pagina.page.Body : null;
    if (!B || B === this.cuerpo) return;
    this.cuerpo = B;
    this.grafico = dispersionCalidadValor(B.puntos, B.sectores);
  }

  contenido(B) {
    const p = B.parametros;
    return html`<div id="pn-screening"><p class="muted">S&amp;P 500 · datos al ${B.fecha_datos}</p>${
      panelSeccion({ titulo: 'Método' }, html`<p>Cada métrica se convierte en un percentil (0–100) <b>dentro del sector</b> de la empresa. <b>Calidad</b> promedia los grupos: ${p.grupos_calidad.join(', ')}. <b>Valor</b> promedia: ${p.grupos_valor.join(', ')}. El puntaje es ${porcentaje(p.peso_calidad)} calidad + ${porcentaje(p.peso_valor)} valor. Las métricas que no tienen sentido para un sector (p. ej. deuda neta/EBITDA en financieras) se omiten, y un múltiplo con pérdidas se trata como dato ausente.</p><div class="best"><b>Cómo leerlo.</b> Es una herramienta para priorizar qué estudiar, no una recomendación de compra. Las empresas sin capitalización (varias clases de acciones o datos de acciones inconsistentes) no tienen valor ni puntaje. Los fundamentales son los últimos reportados y reexpresados; el universo son las empresas actuales del índice. La columna «Revisar» marca valores extremos que conviene comprobar antes de confiar en el puntaje.</div>`)}${
      panelSeccion(
        { titulo: `Calidad vs. valor (${B.con_puntaje} empresas con puntaje)`, nota: 'Arriba a la derecha: buen negocio y barato frente a su sector.' },
        html`<plotly-chart .spec=${this.grafico} .alto=${520}></plotly-chart>`,
      )}${
      panelSeccion({ titulo: `Top ${p.top_general} global` }, tabla(B.top, 'screening-top.csv'))}${
      B.revisar.length
        ? panelSeccion({ titulo: 'Por revisar', nota: 'Tendrían lugar en el Top, pero algún dato es extremo. Se comprueban antes de incluirlas.' }, tabla(B.revisar))
        : nothing}${
      repeat(B.por_sector, (s) => s.sector, (s) => panelSeccion({ titulo: `${s.sector} · top ${s.filas.length} de ${s.total}` }, tabla(s.filas)))}${
      B.sin_puntaje.length
        ? panelSeccion(
            { titulo: `Sin puntaje (${B.sin_puntaje.length})`, nota: 'Sin capitalización, valor o calidad calculables.' },
            html`<ul>${B.sin_puntaje.map((e) => html`<li><b>${e.simbolo}</b>: ${e.motivo}</li>`)}</ul>`,
          )
        : nothing}</div>`;
  }

  render() {
    return pageGate(this.pagina, (page) => (page.Body ? this.contenido(page.Body) : nothing));
  }
}
definir('vista-panel-screening', PanelScreeningView);
