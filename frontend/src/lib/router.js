// Router del sitio sobre la History API: direcciones .html bajo la base del sitio, query y hash como estado, y posición de scroll por entrada.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { BASE } from './base.js';
import { crearEstado } from './estado.js';

const conPrefijo = (t, p) => (!t || t.startsWith(p) ? t : p + t);

// Cambiar solo el hash (ticker) no desplaza la página; una vista nueva vuelve arriba o va al ancla si existe.
export function scrollBehavior(to, from, guardada) {
  if (guardada) return guardada;
  if (to.hash) {
    let el = null;
    try {
      el = document.getElementById(decodeURIComponent(to.hash.slice(1)));
    } catch {}
    if (el) return { el };
  }
  if (to.path === from.path) return false;
  return { top: 0 };
}

// recargar abre una dirección con una carga completa de la página.
export function crearRouter({ base = '/', recargar = (url) => window.location.assign(url) } = {}) {
  const raiz = base.replace(/\/$/, '');
  const scrolls = new Map(); // posición en el historial → scroll
  let cargarVista = null; // (path) → Promise<tag del componente>
  let pedido = 0;
  let pos = 0;

  const armar = (path, query, hash) => {
    const q = new URLSearchParams(query).toString();
    return { path, query, hash, fullPath: path + conPrefijo(q, '?') + hash };
  };
  const deUrl = (u) => {
    const url = new URL(u, 'http://x');
    return armar(url.pathname, Object.fromEntries(url.searchParams), url.hash);
  };
  const deLocation = () => {
    const { pathname, search, hash } = window.location;
    const path = raiz && (pathname === raiz || pathname.startsWith(`${raiz}/`)) ? pathname.slice(raiz.length) : pathname;
    return armar(path || '/', Object.fromEntries(new URLSearchParams(search)), hash);
  };

  // Ruta actual { path, query, hash, fullPath } y vista (tag) que le corresponde.
  const ruta = crearEstado(deLocation());
  const vista = crearEstado(null);

  // Acepta '/pagina.html?x=1#AAPL' o { path, query, hash }; sin path se queda en la página actual.
  const resolver = (to) => (typeof to === 'string' ? deUrl(to) : armar(to.path ?? ruta.value.path, to.query ?? {}, conPrefijo(to.hash ?? '', '#')));
  const href = (to) => raiz + resolver(to).fullPath;

  const guardarScroll = () => scrolls.set(pos, { left: window.scrollX, top: window.scrollY });

  function desplazar(to, from, guardada) {
    // La vista se pinta en microtareas: el ancla puede no existir hasta después de ellas.
    setTimeout(() => {
      const d = scrollBehavior(to, from, guardada);
      if (!d) return;
      if (d.el) d.el.scrollIntoView();
      else window.scrollTo(d.left ?? 0, d.top ?? 0);
    });
  }

  async function navegar(to, { escribir, guardada = null, inicial = false }) {
    const n = ++pedido;
    const from = ruta.value;
    let tag = vista.value;
    if (cargarVista && (inicial || !tag || to.path !== from.path)) {
      try {
        tag = await cargarVista(to.path);
      } catch (e) {
        // Tras publicar una versión nueva los archivos anteriores ya no existen: se abre la dirección con una carga completa.
        if (n === pedido && !inicial) recargar(raiz + to.fullPath);
        else console.error(e);
        return;
      }
      if (n !== pedido) return; // otra navegación la reemplazó mientras bajaba
    }
    escribir?.();
    ruta.value = to;
    vista.value = tag;
    desplazar(to, from, guardada);
  }

  const push = (destino) => {
    const to = resolver(destino);
    if (to.fullPath === ruta.value.fullPath) {
      pedido++; // cancela una navegación pendiente
      desplazar(to, ruta.value, null);
      return Promise.resolve();
    }
    return navegar(to, {
      escribir: () => {
        guardarScroll();
        pos++;
        window.history.pushState({ pos }, '', raiz + to.fullPath);
      },
    });
  };

  const replace = (destino) => {
    const to = resolver(destino);
    return navegar(to, { escribir: () => window.history.replaceState({ pos }, '', raiz + to.fullPath) });
  };

  // Conecta el router al navegador y abre la dirección actual.
  function iniciar(cargador) {
    cargarVista = cargador;
    window.history.scrollRestoration = 'manual';
    pos = window.history.state?.pos ?? 0;
    const guardada = window.history.state?.scroll ?? null;
    window.history.replaceState({ pos }, '');
    window.addEventListener('popstate', (e) => {
      guardarScroll();
      if (e.state?.pos === undefined) {
        // Hash escrito a mano o ancla suelta: es una entrada nueva.
        pos++;
        window.history.replaceState({ pos }, '');
        return void navegar(deLocation(), {});
      }
      pos = e.state.pos;
      navegar(deLocation(), { guardada: scrolls.get(pos) ?? e.state.scroll ?? null });
    });
    window.addEventListener('pagehide', () => {
      window.history.replaceState({ pos, scroll: { left: window.scrollX, top: window.scrollY } }, '');
    });
    return navegar(deLocation(), { inicial: true, guardada });
  }

  return { ruta, vista, href, push, replace, iniciar };
}

export const router = crearRouter({ base: BASE });
