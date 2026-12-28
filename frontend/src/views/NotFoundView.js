// Dirección que no corresponde a ninguna página del sitio.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { html } from '../../vendor/lit.js';
import { enlace } from '../components/basicos.js';
import { shell } from '../controllers/pagina.js';
import { Elemento, definir } from '../lib/elemento.js';

export class NotFoundView extends Elemento {
  connectedCallback() {
    super.connectedCallback();
    shell.value = null;
    document.title = 'Momentum y Scores · Página no encontrada';
  }

  render() {
    return html`<div class="about"><h2>Página no encontrada</h2><p>La dirección no corresponde a ninguna página del sitio. ${enlace('/evaluador.html', 'Volver al inicio')}.</p></div>`;
  }
}
definir('vista-no-encontrada', NotFoundView);
