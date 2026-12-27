// Celdas y encabezados ordenables de las tablas genéricas, como funciones de plantilla.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { html, nothing } from '../../vendor/lit.js';
import { hint } from './basicos.js';

const contenido = (cell) => {
  if (cell.href) {
    return html`<a href=${cell.href} target=${cell.ext ? '_blank' : nothing} rel=${cell.ext ? 'noopener noreferrer' : nothing} title=${cell.ext
      ? `Ver ${cell.text} en stockanalysis.com`
      : nothing}>${cell.ext || cell.strong ? html`<strong>${cell.text}</strong>` : cell.text}</a>`;
  }
  if (cell.dot) return html`<span class=${`dotv ${cell.dot}`} title=${cell.title}></span><span class="sr">${cell.text}</span>`;
  if (cell.pill) return html`<span class=${`pill ${cell.pill}`}>${cell.text}</span>`;
  return cell.strong ? html`<strong>${cell.text}</strong>` : cell.text;
};

// Celda inline de data/*.json o compacta de tablas/*.json, ya normalizada. etiqueta y tarjeta ('t' título, 'p' principal) solo los usa la
// vista de tarjetas en móvil; v es el valor crudo con que se ordena.
export function celda(cell, { hidden = false, etiqueta = '', tarjeta = '' } = {}) {
  const clase = [cell.cls, tarjeta === 't' && 'tit', tarjeta === 'p' && 'pri'].filter(Boolean).join(' ');
  return html`<td data-views=${cell.views || nothing} class=${clase} data-label=${etiqueta || nothing} data-v=${cell.v || nothing} title=${cell.title && !cell.dot
    ? cell.title
    : nothing} ?hidden=${hidden}>${contenido(cell)}</td>`;
}

// Encabezado ordenable: botón con la flecha del orden actual y, si hay, la ayuda.
export function encabezado(col, { sorted = false, desc = false, hidden = false, alOrdenar }) {
  return html`<th data-views=${col.Views || nothing} class=${col.Num ? 'r' : ''} data-type=${col.Num ? 'num' : 'text'} data-dir=${col.Dir ?? nothing} data-initial=${col.Initial || nothing} aria-sort=${sorted
    ? (desc ? 'descending' : 'ascending')
    : 'none'} ?hidden=${hidden}><button type="button" class="sort" @click=${alOrdenar}>${col.Label}<span class="arrow">${sorted ? (desc ? ' ▼' : ' ▲') : ''}</span></button>${col.Help
    ? hint(col.Help)
    : nothing}</th>`;
}
