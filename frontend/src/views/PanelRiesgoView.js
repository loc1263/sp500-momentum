// Riesgo y retorno de las acciones del S&P 500: dispersión, mercado de referencia, extremos de Sharpe, resumen por sector y correlaciones.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { html, nothing } from '../../vendor/lit.js';
import '../components/PanelTable.js';
import '../components/PlotlyChart.js';
import { pageGate, panelSeccion } from '../components/basicos.js';
import { Pagina } from '../controllers/pagina.js';
import { Elemento, definir } from '../lib/elemento.js';
import { correlacionSectores, dispersionRiesgo, mercadoIndice } from '../lib/panel-graficos.js';
import { columnasMovimientos, columnasRiesgo, columnasSector } from '../lib/panel.js';

const tabla = (columnas, filas, descargable) =>
  html`<panel-table .columnas=${columnas} .filas=${filas} .descargable=${descargable}></panel-table>`;
const grafico = (spec, alto) => html`<plotly-chart .spec=${spec} .alto=${alto}></plotly-chart>`;

export class PanelRiesgoView extends Elemento {
  constructor() {
    super();
    this.pagina = new Pagina(this, 'panel-riesgo');
  }

  willUpdate() {
    const B = this.pagina.state === 'ready' ? this.pagina.page.Body : null;
    if (!B || B === this.cuerpo) return;
    this.cuerpo = B;
    this.graficos = {
      dispersion: dispersionRiesgo(B.puntos, B.sectores),
      mercado: mercadoIndice({ referencia: B.referencia, fechas: B.fechas, indice: B.indice, caida: B.caida }),
      correlacion: correlacionSectores(B.correlacion),
    };
  }

  contenido(B) {
    const p = B.parametros;
    const libre = `${(p.tasa_libre_riesgo * 100).toFixed(2).replace('.', ',')}%`;
    const umbral = `${Math.round(p.umbral_alerta_diaria * 100)}%`;
    return html`<div id="pn-riesgo"><p class="muted">S&amp;P 500 · ${B.empresas} acciones · datos al ${B.fecha_datos}</p>${
      panelSeccion({ titulo: 'Método' }, html`<p>Retorno y volatilidad se calculan con el precio ajustado por dividendos y splits (retornos diarios, ${p.dias_bolsa_anio} sesiones por año). <b>CAGR</b>: retorno anualizado en la ventana disponible. <b>Sharpe</b> = (CAGR − tasa libre de riesgo) / volatilidad, con tasa libre de riesgo ${libre} (${B.referencia.fuente_tasa}). <b>Beta</b> y <b>correlación</b>: frente a ${B.referencia.nombre}. Las acciones con menos de ${p.min_sesiones} sesiones no tienen métricas anuales. Las que no cubren casi toda la ventana (p. ej. una salida a bolsa reciente) tampoco muestran CAGR, Sharpe ni Calmar: su ventana sería distinta a la del resto.</p><div class="best"><b>Sesgo de supervivencia.</b> El universo son las empresas que hoy están en el S&amp;P 500; las que salieron del índice en estos años no están, por lo que los retornos históricos resultan más altos de lo que habría obtenido un inversor en cada momento.</div>`)}${
      panelSeccion({ titulo: 'Riesgo vs. retorno', nota: 'Cada punto es una acción; el color indica el sector.' }, grafico(this.graficos.dispersion, 520))}${
      panelSeccion({ titulo: 'Mercado de referencia y caídas' }, grafico(this.graficos.mercado, 460))}${
      panelSeccion({ titulo: `Mayor Sharpe (top ${p.cantidad_extremos})` }, tabla(columnasRiesgo, B.mejores, 'riesgo-mayor-sharpe.csv'))}${
      panelSeccion({ titulo: `Menor Sharpe (últimas ${p.cantidad_extremos})` }, tabla(columnasRiesgo, B.peores, 'riesgo-menor-sharpe.csv'))}${
      panelSeccion({ titulo: 'Resumen por sector' }, tabla(columnasSector, B.por_sector, 'riesgo-por-sector.csv'))}${
      panelSeccion(
        { titulo: 'Correlación entre sectores', nota: 'Correlación de los retornos diarios de la cartera equiponderada de cada sector.' },
        grafico(this.graficos.correlacion, 520),
      )}${
      B.n_movimientos > 0
        ? panelSeccion(
            {
              titulo: `Movimientos diarios extremos (${B.n_movimientos} acciones)`,
              nota: `Días con un movimiento mayor a ${umbral}. Pueden ser reales (resultados, adquisiciones) o errores de datos; conviene revisarlos.`,
            },
            html`<panel-table .columnas=${columnasMovimientos} .filas=${B.movimientos} .ordenable=${false}></panel-table>`,
          )
        : nothing}</div>`;
  }

  render() {
    return pageGate(this.pagina, (page) => (page.Body ? this.contenido(page.Body) : nothing));
  }
}
definir('vista-panel-riesgo', PanelRiesgoView);
