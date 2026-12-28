// Acerca de: qué es la aplicación, qué muestra cada sección, conceptos, datos y límites.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { html } from '../../vendor/lit.js';
import { pageGate } from '../components/basicos.js';
import { Pagina } from '../controllers/pagina.js';
import { Elemento, definir } from '../lib/elemento.js';

const tarjetas = (items) => html`<div class="cards">${items.map((i) => html`<div class="item"><strong>${i.Name}</strong><p>${i.Text}</p></div>`)}</div>`;

export class AboutView extends Elemento {
  constructor() {
    super();
    this.pagina = new Pagina(this, 'about');
  }

  render() {
    return pageGate(this.pagina, (page) => html`<div class="about"><h2>Qué es esta aplicación</h2><p>Reúne en un solo sitio el análisis fundamental de las empresas del S&amp;P 500, el canal de desviación estándar del precio, rankings de ETFs y acciones, una cartera de <strong>momentum residual</strong>, un panel del S&amp;P 500, la rotación por sectores y un visor de rendimientos. Todo muestra la foto de la última corrida.</p><p class="muted">Herramienta de análisis personal y educativa. <strong>No es una recomendación de inversión.</strong></p><h2>Qué muestra cada sección</h2>${tarjetas(page.Body.Sections)}<h2>Conceptos clave</h2>${tarjetas(page.Body.Concepts)}<h2>Datos</h2><dl>${page.Body.Sources.map(
      (i) => html`<dt>${i.Name}</dt><dd>${i.Text}</dd>`,
    )}</dl><details open><summary>Límites a tener presentes</summary><ul>${page.Body.Limits.map((l) => html`<li>${l}</li>`)}</ul></details></div>`);
  }
}
definir('vista-about', AboutView);
