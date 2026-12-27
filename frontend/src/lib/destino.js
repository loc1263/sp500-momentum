// Convierte los hrefs relativos que arma el backend (visor.html, empresa.html#AAPL) y los del router (bajo la base del sitio) en destinos.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-01

import { PAGES } from '../pages.js';
import { BASE } from './base.js';

// null si el href no apunta a una página del sitio (externo, descarga, ancla suelta).
export function destino(href) {
  if (!href || /^[a-z][a-z0-9+.-]*:/i.test(href) || href.startsWith('//')) return null;
  const relativo = href.startsWith(BASE) ? href.slice(BASE.length) : href;
  const [ruta, ...resto] = relativo.replace(/^\.\//, '').split('#');
  if (ruta.includes('/') || ruta.includes('?')) return null;
  const nombre = ruta.replace(/\.html$/, '');
  if (!PAGES.includes(nombre)) return null;
  return { path: `/${nombre}.html`, hash: resto.length ? `#${resto.join('#')}` : '' };
}
