// Cáscara común de todas las páginas: encabezado, botones Home / About / Tema, pestañas, submenú del grupo activo y pie. Lee la cáscara que arma el backend.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { html, nothing } from '../../vendor/lit.js';
import { shell } from '../controllers/pagina.js';
import { destino } from '../lib/destino.js';
import { Elemento, definir } from '../lib/elemento.js';
import { Observa } from '../lib/estado.js';
import { router } from '../lib/router.js';
import { alternarTema, etiquetaTema, tema } from '../lib/tema.js';
import './Buscador.js';

const aRuta = (href) => destino(href) ?? { path: '/', hash: '' };

function vinculo(href, contenido, clase, actual) {
  const to = aRuta(href);
  const navegar = (e) => {
    if (e.defaultPrevented || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
    e.preventDefault();
    router.push(to);
  };
  return html`<a class=${clase} href=${router.href(to)} aria-current=${actual ? 'page' : nothing} @click=${navegar}>${contenido}</a>`;
}

const activo = (g) => g.Links.some((l) => l.Active);

export class AppShell extends Elemento {
  static properties = { contenido: { attribute: false }, movil: { state: true } };

  constructor() {
    super();
    this.contenido = '';
    this.movil = false;
    new Observa(this, shell, tema, router.ruta);
  }

  tecla = (e) => {
    if (e.key === 'Escape') this.movil = false;
  };

  connectedCallback() {
    super.connectedCallback();
    document.addEventListener('keydown', this.tecla);
  }

  disconnectedCallback() {
    super.disconnectedCallback();
    document.removeEventListener('keydown', this.tecla);
  }

  // Al cambiar de dirección se cierra el menú móvil.
  willUpdate() {
    const { fullPath } = router.ruta.value;
    if (this.direccion !== undefined && fullPath !== this.direccion) this.movil = false;
    this.direccion = fullPath;
  }

  cabecera(s) {
    return html`<header class="top"><div class="barra"><h1 class="marca">${s.SiteName}</h1><div class="corner"><buscador-global></buscador-global>${vinculo(
      s.Home.Href, s.Home.Label, s.Home.Active ? 'btn active' : 'btn',
    )}${s.About.Label
      ? vinculo(s.About.Href, s.About.Label, s.About.Active ? 'btn active' : 'btn')
      : nothing}<button id="theme" class="btn" type="button" aria-label="Cambiar tema claro/oscuro" title="Cambiar tema" @click=${alternarTema}>${etiquetaTema()}</button></div></div><h2 class="section">${s.Title}</h2><p class="sub">${s.Sub}</p></header>`;
  }

  menu(s) {
    return html`<nav class="tabs" aria-label="Secciones"><button class="burger" type="button" aria-expanded=${String(this.movil)} aria-controls="menu-lista" @click=${() => (this.movil = !this.movil)}><span class="burger-icon" aria-hidden="true"></span>Menú </button><ul id="menu-lista" class=${this.movil ? 'menu open' : 'menu'}>${s.Groups.map(
      (g) => html`<li>${vinculo(g.Links[0].Href, g.Label || g.Links[0].Label, activo(g) ? 'tab active' : 'tab', activo(g))}</li>`,
    )}</ul></nav>`;
  }

  render() {
    const s = shell.value;
    // Los grupos de varias páginas ocupan una sola pestaña; sus páginas van en un submenú dentro de la vista.
    const submenu = s?.Groups.find((g) => g.Links.length > 1 && activo(g));
    // El pie viene como un solo texto del backend: la fecha de generación y el aviso van en párrafos aparte.
    const pie = (s?.Footer ?? '').split(/(?<=\.)\s+/).filter(Boolean);
    return html`<main class="page">${s ? nothing : html`<div class="reserva-cascara" aria-hidden="true"></div>`}${s ? this.cabecera(s) : nothing}${s ? this.menu(s) : nothing}${submenu
      ? html`<nav class="seg subnav" aria-label=${submenu.Label ?? nothing}>${submenu.Links.map((l) => vinculo(l.Href, l.Label, l.Active ? 'active' : '', l.Active))}</nav>`
      : nothing}<div class="contenido">${this.contenido}</div>${s ? html`<footer>${pie.map((t, i) => html`<p class=${i > 0 ? 'aviso' : ''}>${t}</p>`)}</footer>` : nothing}</main>`;
  }
}
definir('app-shell', AppShell);
