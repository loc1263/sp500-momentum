// Ruta base del sitio, con barra final. topwx web define __BASE__ (p. ej. /sp500-momentum/); en las pruebas es la raíz.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

export const BASE = typeof __BASE__ === 'undefined' ? '/' : __BASE__;
