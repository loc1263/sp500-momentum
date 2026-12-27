// Pruebas de claveEmpresa: clave de la ficha a partir del hash.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-01

import { describe, expect, it } from '../pruebas.js';
import { claveEmpresa } from './empresa.js';

describe('claveEmpresa', () => {
  it('pone en mayúsculas y reemplaza lo raro por «_», igual que el backend', () => {
    expect(claveEmpresa('#okta')).toBe('OKTA');
    expect(claveEmpresa('#brk/b')).toBe('BRK_B');
    expect(claveEmpresa('#brk-b')).toBe('BRK-B');
    expect(claveEmpresa('')).toBe('');
    expect(claveEmpresa('#%E0%A4%A')).toBe('_E0_A4_A');
  });
});
