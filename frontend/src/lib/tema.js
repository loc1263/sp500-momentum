// Tema claro / oscuro: lee y cambia data-theme en <html> (el script de index.html lo fija antes de pintar) y lo recuerda en localStorage.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { crearEstado } from './estado.js';

export const tema = crearEstado(typeof document === 'undefined' ? 'light' : document.documentElement.dataset.theme || 'light');

export const etiquetaTema = () => (tema.value === 'dark' ? '☀️ Claro' : '🌙 Oscuro');

export function alternarTema() {
  const nuevo = tema.value === 'dark' ? 'light' : 'dark';
  // El atributo cambia antes de avisar: los gráficos leen los colores del tema al repintarse.
  document.documentElement.dataset.theme = nuevo;
  tema.value = nuevo;
  try {
    localStorage.setItem('theme', nuevo);
  } catch {}
}
