// Ficha de una empresa del S&P 500: valoración, calidad, precio, riesgo, fundamentales, gestores que la tienen y comparables.
// El símbolo sale del hash (panel-ficha.html#AAPL) y la ficha, con las medianas del sector y los comparables ya calculados, de panel/fichas/<SIMBOLO>.json.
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
import { flujo, margenes, perfilSector, precioCaida, resultadosTrimestre, solidez } from '../lib/panel-graficos.js';
import { AVISOS_ACCIONES, claveHash, columnasComparables, columnasGestoresEnEmpresa, mult, num, pct, puntos, usd } from '../lib/panel.js';

const grafico = (spec, alto) => html`<plotly-chart .spec=${spec} .alto=${alto}></plotly-chart>`;
const tabla = (columnas, filas) => html`<panel-table .columnas=${columnas} .filas=${filas}></panel-table>`;

export class PanelFichaView extends Elemento {
  constructor() {
    super();
    this.pagina = new Pagina(this, 'panel-ficha');
    this.detalle = new Detalle(this, {
      claveDe: (h) => claveHash(h, true),
      rutaDe: (k) => `panel/fichas/${k}.json`,
      extra: ['panel/fechas.json'],
    });
  }

  willUpdate() {
    const f = this.detalle.datos;
    const fechas = this.detalle.adicionales[0];
    if (!f?.empresa || (f === this.ficha && fechas === this.fechas)) return;
    Object.assign(this, { ficha: f, fechas });
    const hayTrimestres = f.trimestres.length > 0;
    this.graficos = {
      perfil: f.perfil.length ? perfilSector(f.perfil) : null,
      precio: precioCaida(f, fechas ?? [], 200),
      resultados: hayTrimestres ? resultadosTrimestre(f.trimestres) : null,
      margenes: hayTrimestres ? margenes(f.trimestres) : null,
      flujo: hayTrimestres ? flujo(f.trimestres) : null,
      solidez: hayTrimestres ? solidez(f.trimestres) : null,
    };
  }

  // El título de la ficha se impone al de la página, llegue esta antes o después.
  updated() {
    const f = this.detalle.datos;
    const { page } = this.pagina;
    const e = f?.empresa;
    if (!e || (f === this.metaFicha && page === this.metaPagina)) return;
    this.metaFicha = f;
    this.metaPagina = page;
    fijarMeta({
      titulo: `${e.simbolo} · ${e.nombre}`,
      descripcion: `Ficha de ${e.nombre} (${e.simbolo}), ${e.sector}: valoración, calidad, precio, riesgo y fundamentales.`,
    });
  }

  contenido() {
    const { datos: f, cargado } = this.detalle;
    const e = f?.empresa;
    return html`<div id="pn-ficha"><div class="head">${
      migas([{ texto: 'Panel SP500', to: '/panel.html' }, { texto: 'Empresas', to: '/panel-empresas.html' }, { texto: e?.simbolo ?? 'Ficha' }])}${
      f ? nothing : html`<p class="muted">${cargado ? 'No hay datos de esa empresa en el panel.' : 'Cargando…'}</p>`}</div>${
      f && e ? this.fichaDe(f, e) : nothing}</div>`;
  }

  fichaDe(f, e) {
    // «sector: <mediana>» debajo de cada valor.
    const tarjeta = (etiqueta, campo, formato) => ({ etiqueta, valor: formato(e[campo]), nota: `sector: ${formato(f.mediana_sector[campo] ?? null)}` });
    const aviso = e.acciones ? AVISOS_ACCIONES[e.acciones] : '';
    const rango = e.rank_sector !== null ? `#${e.rank_sector} de ${e.empresas_sector} en su sector` : 'sin puntaje';
    const libre = `${((f.tasa_libre_riesgo ?? 0) * 100).toFixed(2).replace('.', ',')}%`;
    const g = this.graficos;
    return html`<div><div class="head"><h3><strong>${e.simbolo}</strong> <span class="name">${e.nombre}</span></h3><p class="muted facts">${e.sector} · ${e.subindustria} · datos al ${f.fecha_datos}</p></div>${
      aviso ? html`<div class="best"><b>Datos a tener en cuenta.</b> ${aviso}</div>` : nothing}${
      e.alertas.length ? html`<div class="best"><b>Revisar.</b> ${e.alertas.join(' · ')}.</div>` : nothing}${
      panelSeccion({ titulo: 'Resumen' }, panelCards([
        { etiqueta: 'Precio', valor: num(e.precio), nota: e.fecha_precio ? `al ${e.fecha_precio}` : '' },
        { etiqueta: 'Capitalización', valor: usd(e.capitalizacion), nota: `acciones: ${(e.acciones ?? '–').replace('_', ' ')}` },
        { etiqueta: 'Puntaje', valor: puntos(e.puntaje), nota: rango },
        { etiqueta: 'Calidad', valor: puntos(e.calidad), nota: '0–100 frente al sector' },
        { etiqueta: 'Valor', valor: puntos(e.valor), nota: '0–100 frente al sector' },
        { etiqueta: 'Último período', valor: e.ultimo_periodo ?? '–', nota: 'fundamentales' },
      ]))}${
      panelSeccion({ titulo: 'Valoración', nota: 'Debajo de cada valor, la mediana del sector. El rendimiento al accionista suma dividendos y recompras.' }, panelCards([
        tarjeta('P/E', 'pe', mult), tarjeta('EV/EBITDA', 'ev_ebitda', mult), tarjeta('P/S', 'ps', mult), tarjeta('P/B', 'pb', mult),
        tarjeta('FCF yield', 'fcf_yield', pct), tarjeta('Rend. al accionista', 'rend_accionista', pct),
      ]))}${
      panelSeccion({ titulo: 'Calidad del negocio' }, panelCards([
        tarjeta('ROE', 'roe', pct), tarjeta('ROA', 'roa', pct), tarjeta('Margen operativo', 'margen_operativo', pct), tarjeta('Margen FCF', 'margen_fcf', pct),
        tarjeta('Deuda neta / EBITDA', 'deuda_neta_ebitda', mult), tarjeta('Cobertura de intereses', 'cobertura_intereses', mult),
        tarjeta('Crec. ingresos (12 m)', 'crec_ingresos', pct), tarjeta('Crec. utilidad op. (12 m)', 'crec_utilidad_op', pct),
      ]))}${
      f.perfil.length ? panelSeccion({ titulo: 'Perfil frente al sector' }, grafico(g.perfil, 120 + 26 * f.perfil.length)) : nothing}${
      panelSeccion({ titulo: 'Precio y caídas (5 años)' }, grafico(g.precio, 520))}${
      panelSeccion(
        { titulo: 'Riesgo y retorno', nota: `Precio ajustado por dividendos y splits; tasa libre de riesgo ${libre}. Sin sesiones suficientes (menos de un año) las métricas anuales no se calculan.` },
        panelCards([
          tarjeta('Retorno 1 año', 'retorno_1a', pct), tarjeta('Retorno 3 años', 'retorno_3a', pct), tarjeta('CAGR', 'cagr', pct),
          tarjeta('Volatilidad anual', 'vol', pct), tarjeta('Sharpe', 'sharpe', num), tarjeta('Caída máxima', 'max_dd', pct), tarjeta('Beta', 'beta', num),
          { etiqueta: 'Corr. con el mercado', valor: num(e.corr_mercado), nota: f.referencia.nombre },
        ]),
      )}${
      f.trimestres.length
        ? html`${panelSeccion({ titulo: 'Ingresos y utilidad por trimestre' }, grafico(g.resultados, 380))}${
            panelSeccion({ titulo: 'Márgenes (últimos 12 meses)' }, grafico(g.margenes, 380))}${
            panelSeccion({ titulo: 'Utilidad, EBITDA y flujo de caja libre (últimos 12 meses)' }, grafico(g.flujo, 380))}${
            panelSeccion({ titulo: 'Solidez financiera', nota: 'Deuda neta considera solo la deuda de largo plazo no corriente.' }, grafico(g.solidez, 380))}`
        : nothing}${
      f.gestores.length
        ? panelSeccion(
            {
              titulo: `Gestores que la tienen (13F · ${f.gestores.length})`,
              nota: 'Gestores conocidos que la tenían en su último 13F vigente, con su peso en la cartera reportada y el cambio frente al trimestre anterior.',
            },
            tabla(columnasGestoresEnEmpresa, f.gestores),
          )
        : nothing}${
      panelSeccion(
        { titulo: `Comparables · ${e.subindustria}`, nota: 'Misma subindustria (o sector si hay pocas empresas), ordenadas por capitalización.' },
        tabla(columnasComparables, f.comparables),
      )}</div>`;
  }

  render() {
    return pageGate(this.pagina, () => this.contenido());
  }
}
definir('vista-panel-ficha', PanelFichaView);
