// Pruebas de claveEmpresa: clave de la ficha a partir del hash.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-01

import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { claveEmpresa } from './empresa.js';

describe('claveEmpresa', () => {
  it('pone en mayúsculas y reemplaza lo raro por «_», igual que el backend', () => {
    assert.equal(claveEmpresa('#okta'), 'OKTA');
    assert.equal(claveEmpresa('#brk/b'), 'BRK_B');
    assert.equal(claveEmpresa('#brk-b'), 'BRK-B');
    assert.equal(claveEmpresa(''), '');
    assert.equal(claveEmpresa('#%E0%A4%A'), '_E0_A4_A');
  });
});
