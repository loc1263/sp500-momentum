// Raíz de la app: la cáscara común y la vista de la ruta actual.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { html, keyed } from '../vendor/lit.js';
import './components/AppShell.js';
import { Elemento, definir } from './lib/elemento.js';
import { Observa } from './lib/estado.js';
import { router } from './lib/router.js';

export class AppRaiz extends Elemento {
  constructor() {
    super();
    // La ruta cambia antes que la vista: basta con observar ambas, el repintado se agrupa.
    new Observa(this, router.ruta, router.vista);
  }

  // Un componente nuevo por página; cambiar solo el hash o la query conserva el que está.
  vistaActual() {
    const { path } = router.ruta.value;
    const tag = router.vista.value;
    if (tag && (path !== this.path || tag !== this.tag)) Object.assign(this, { path, tag, nodo: document.createElement(tag) });
    return this.nodo ? keyed(this.path, html`<div class="vista">${this.nodo}</div>`) : '';
  }

  render() {
    return html`<app-shell .contenido=${this.vistaActual()}></app-shell>`;
  }
}
definir('app-raiz', AppRaiz);
