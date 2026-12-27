// Evaluador de empresas: listado con filtros (mercado, sector, veredicto, texto), orden y un punto de color por categoría.
// Cada fila lleva a su página (empresa.html#<TICKER>).
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { html, live } from '../../vendor/lit.js';
import { BASE } from '../lib/base.js';
import '../components/DataTable.js';
import '../components/EvaluadorCompleto.js';
import { hint, opciones, pageGate } from '../components/basicos.js';
import { Pagina } from '../controllers/pagina.js';
import { Elemento, definir } from '../lib/elemento.js';

const XLSX = `${BASE}evaluador.xlsx`;

function inicialDe(page) {
  const o = page?.Body?.UniverseOp ?? [];
  return { filters: { universe: (o.find((x) => x.Selected) ?? o[0])?.Value ?? '', sector: '', verdict: '' }, bools: { solid: false, cheap: false } };
}

export class EvaluadorView extends Elemento {
  constructor() {
    super();
    this.pagina = new Pagina(this, 'evaluador');
  }

  willUpdate() {
    if (this.pagina.page !== this.previa) {
      this.previa = this.pagina.page;
      this.inicial = inicialDe(this.previa);
    }
  }

  controles(page, t) {
    const { filters, bools, search } = t.state;
    const { UniverseOp, Sectors, Verdicts, Date: fecha } = page.Body;
    return html`<div class="controls"><label>Mercado <select data-filter="universe" @change=${t.alCambiar('filters', 'universe')}>${opciones(
      UniverseOp.map((o) => [o.Value, o.Label]),
      filters.universe,
    )}</select></label><label>Sector <select data-filter="sector" @change=${t.alCambiar('filters', 'sector')}><option value="">Todos</option>${Sectors.map(
      (x) => html`<option .selected=${x === filters.sector}>${x}</option>`,
    )}</select></label><label>Veredicto <select data-filter="verdict" @change=${t.alCambiar('filters', 'verdict')}><option value="">Todos</option>${opciones(
      Verdicts.map((v) => [v.Value, v.Label]),
      filters.verdict,
    )}</select></label><label class="check"><input type="checkbox" data-filter-bool="solid" .checked=${live(bools.solid)} @change=${t.alCambiar('bools', 'solid')}> Sólida</label><label class="check"><input type="checkbox" data-filter-bool="cheap" .checked=${live(bools.cheap)} @change=${t.alCambiar('bools', 'cheap')}> Barata</label><label class="grow">Buscar <input type="search" data-search placeholder="Ticker o nombre" .value=${live(search)} @input=${t.alCambiar('search')}></label><a class="btn" href=${XLSX} download=${`Evaluador-Analisis-Fundamental-${fecha.replaceAll('-', '')}.xlsx`} title="Todas las empresas y todas sus métricas en Excel, con color por nivel y sin aplicar los filtros">Exportar Excel</a></div><p class="muted">Haga clic en una empresa para ver su análisis. El veredicto resume las categorías: «Bien» si el promedio es alto y ninguna es una alerta, «Alerta» si es bajo. La columna «Sólida y barata» es aparte: marca las empresas con Rentabilidad y Caja en «Bien» y poca deuda frente a lo que generan (sólida) y con P/E, EV/EBITDA y EV/FCF sin ninguno caro (barata). Es un filtro para revisar, no una recomendación; los bancos no califican como sólidos porque no tienen sección de deuda.</p>`;
  }

  contenido(page) {
    const { Total, Universes, Date: fecha, Categories, Cols, ColSpan, CatCols } = page.Body;
    return html`<p class="range overview"><strong>Empresas evaluadas</strong> ${Total} <span class="muted">(${Universes})</span> · <strong>Datos generados</strong> ${fecha} <span class="muted">(Yahoo Finance, últimos estados publicados)</span> · <strong>Qué evalúa</strong> ${Categories} categorías <span class="muted">(rentabilidad, crecimiento, caja, deuda, valoración, tendencia y competidores)</span></p><data-table .urlKey=${'t'} .src=${'tablas/evaluador.json'} .cols=${Cols} .initial=${this.inicial} .emptyText=${'Ninguna empresa coincide con los filtros.'} .colspan=${ColSpan} .controles=${(t) => this.controles(page, t)} .headExtra=${CatCols.map(
      (c) => html`<th class="cat" title=${c.Title}>${c.Title}${hint(c.Why)}</th>`,
    )}></data-table><p class="muted legend">Puntos de las categorías: <span class="dotv good"></span> bien · <span class="dotv warn"></span> atención · <span class="dotv bad"></span> alerta · <span class="dotv na"></span> sin datos. En Valoración, «bien» es barata y «alerta» cara.</p><evaluador-completo></evaluador-completo>`;
  }

  render() {
    return pageGate(this.pagina, (page) => this.contenido(page));
  }
}
definir('vista-evaluador', EvaluadorView);
