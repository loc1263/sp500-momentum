// Piezas sin estado, como funciones de plantilla: ayuda, migas, esqueleto, estados de página, paginador y secciones del Panel SP500.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { html, nothing, repeat } from '../../vendor/lit.js';
import { router } from '../lib/router.js';

const veces = (n, f) => Array.from({ length: n }, (_, i) => f(i));

// Signo «?» con la ayuda como título.
export const hint = (texto = '') => html`<span class="hint" tabindex="0" role="img" aria-label=${texto} title=${texto}>?</span>`;

// Enlace a una página del sitio: href absoluto bajo la base; instalarEnlaces convierte el clic en navegación sin recarga.
export const enlace = (to, contenido, clase) => html`<a class=${clase ?? nothing} href=${router.href(to)}>${contenido}</a>`;

// Migas de pan: items [{ texto, to? }]; el último, sin enlace, es la página.
export const migas = (items) => html`<nav class="migas" aria-label="Ruta de navegación"><ol>${items.map(
  (m) => html`<li>${m.to ? enlace(m.to, m.texto) : html`<span aria-current="page">${m.texto}</span>`}</li>`,
)}</ol></nav>`;

// Marcador de posición decorativo mientras baja una página.
export const esqueleto = (filas = 8) => html`<div class="esq" aria-hidden="true"><span class="sk sk-titulo"></span><span class="sk sk-linea"></span><span class="sk sk-linea corta"></span><div class="esq-tabla"><span class="sk sk-cab"></span>${veces(filas, () => html`<span class="sk sk-fila"></span>`)}</div></div>`;

const AVISOS = { loading: 'Cargando…', error: 'No se pudieron cargar los datos de la página.' };

// Estados de una página de datos. pagina es un controlador Pagina; contenido(page) solo se evalúa con los datos listos.
export function pageGate(pagina, contenido) {
  const { page, state } = pagina;
  const cuerpo = {
    loading: () => esqueleto(),
    error: () => html`<div class="estado-error">
      <p class="best error">No se pudieron cargar los datos de la página. Ejecute topwx site (en backend/) y vuelva a armar el sitio.</p>
      <button class="btn" type="button" @click=${pagina.cargar}>Reintentar</button>
    </div>`,
    missing: () => html`<p class="best error">${page.Body}</p>`,
  }[state];
  return html`<p class="sr" role="status" aria-live="polite">${AVISOS[state] ?? ''}</p>${cuerpo ? cuerpo() : contenido(page)}`;
}

// Paginador (« ‹ Página N de M › »): se oculta si todas las filas caben en una página. alIr recibe first, prev, next o last.
export function pager({ page, size, total, alIr, label = 'Paginación de la tabla', id }) {
  const pages = Math.max(1, Math.ceil(total / size));
  const boton = (go, texto, aria, inactivo) =>
    html`<button type="button" data-go=${go} aria-label=${aria} ?disabled=${inactivo} @click=${() => alIr(go)}>${texto}</button>`;
  return html`<nav class="pager" id=${id ?? nothing} aria-label=${label} ?hidden=${total <= size}>${total > size
    ? html`<span class="muted">${page * size + 1}–${Math.min(total, (page + 1) * size)} de ${total}</span><span class="btns">${boton('first', '«', 'Primera página', page === 0)}${boton('prev', '‹', 'Página anterior', page === 0)}<span class="cur">Página ${page + 1} de ${pages}</span>${boton('next', '›', 'Página siguiente', page >= pages - 1)}${boton('last', '»', 'Última página', page >= pages - 1)}</span>`
    : nothing}</nav>`;
}

// Fila de indicadores del Panel SP500: items [{ etiqueta, valor, nota? }].
export const panelCards = (items) => html`<div class="pn-cards">${items.map(
  (i) => html`<div class="pn-card"><div class="pn-et">${i.etiqueta}</div><div class="pn-val">${i.valor}</div><div class="pn-nota">${i.nota ?? ''}</div></div>`,
)}</div>`;

// Sección del Panel SP500: título, nota opcional y contenido.
export const panelSeccion = ({ titulo, nota = '' }, contenido) => html`<section class="pn-sec"><h3>${titulo}</h3>${nota
  ? html`<p class="muted pn-nota-sec">${nota}</p>`
  : nothing}${contenido}</section>`;

// <option> de un <select>: opciones [[valor, texto]]. Se marca la opción y no el valor del <select>, que Lit fija antes de crear las opciones.
export const opciones = (lista, elegida) =>
  repeat(lista, ([v]) => v, ([v, texto]) => html`<option value=${v} .selected=${v === elegida}>${texto}</option>`);
