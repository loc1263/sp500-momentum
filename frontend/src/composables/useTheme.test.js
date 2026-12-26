// Pruebas de useTheme: alterna data-theme y lo guarda; no depende del tema del sistema.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-04

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

async function cargar(inicial = 'dark') {
  vi.resetModules();
  document.documentElement.dataset.theme = inicial;
  return (await import('./useTheme.js')).useTheme();
}

beforeEach(() => localStorage.clear());
afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe('useTheme', () => {
  it('parte del tema fijado en <html>', async () => {
    const t = await cargar('light');
    expect(t.tema.value).toBe('light');
    expect(t.etiqueta.value).toBe('🌙 Oscuro');
  });

  it('alterna, actualiza <html> y recuerda la elección', async () => {
    const t = await cargar('dark');
    expect(t.etiqueta.value).toBe('☀️ Claro');
    t.alternar();
    expect(t.tema.value).toBe('light');
    expect(document.documentElement.dataset.theme).toBe('light');
    expect(localStorage.getItem('theme')).toBe('light');
    t.alternar();
    expect(document.documentElement.dataset.theme).toBe('dark');
  });

  it('funciona aunque localStorage falle', async () => {
    const t = await cargar('dark');
    const falla = () => {
      throw new Error('bloqueado');
    };
    vi.spyOn(Storage.prototype, 'setItem').mockImplementation(falla);
    vi.spyOn(Storage.prototype, 'getItem').mockImplementation(falla);
    expect(() => t.alternar()).not.toThrow();
    expect(t.tema.value).toBe('light');
  });
});
