// Base de los componentes: Lit sin shadow DOM (los estilos de site.css son globales) y sin caja propia, para no alterar el diseño.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { LitElement } from '../../vendor/lit.js';

export class Elemento extends LitElement {
  createRenderRoot() {
    return this;
  }

  connectedCallback() {
    this.style.display = 'contents';
    super.connectedCallback();
  }
}

// Registro tolerante a que el módulo se evalúe más de una vez (las pruebas lo vuelven a importar con otra consulta).
export function definir(tag, clase) {
  if (!customElements.get(tag)) customElements.define(tag, clase);
}
