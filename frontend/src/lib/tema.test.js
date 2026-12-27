// Pruebas del tema: alterna data-theme y lo guarda; no depende del tema del sistema.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-04

import { afterEach, beforeEach, describe, expect, it, spyOn } from '../pruebas.js';
import { alternarTema, etiquetaTema, tema } from './tema.js';

// La página de pruebas parte con data-theme="light".
const inicial = tema.value;
const espias = [];

beforeEach(() => {
  localStorage.removeItem('theme');
  if (tema.value !== 'light') alternarTema();
});
afterEach(() => espias.splice(0).forEach((e) => e.mockRestore()));

describe('tema', () => {
  it('parte del tema fijado en <html>', () => {
    expect(inicial).toBe('light');
    expect(etiquetaTema()).toBe('🌙 Oscuro');
  });

  it('alterna, actualiza <html> y recuerda la elección', () => {
    alternarTema();
    expect(tema.value).toBe('dark');
    expect(etiquetaTema()).toBe('☀️ Claro');
    expect(document.documentElement.dataset.theme).toBe('dark');
    expect(localStorage.getItem('theme')).toBe('dark');
    alternarTema();
    expect(document.documentElement.dataset.theme).toBe('light');
    expect(localStorage.getItem('theme')).toBe('light');
  });

  it('funciona aunque localStorage falle', () => {
    const guardar = spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
      throw new Error('bloqueado');
    });
    espias.push(guardar);
    alternarTema();
    expect(guardar).toHaveBeenCalled();
    expect(tema.value).toBe('dark');
  });
});
