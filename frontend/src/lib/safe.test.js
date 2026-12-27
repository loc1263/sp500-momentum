// Pruebas de safe.js: qué enlaces se aceptan y cuáles se reemplazan por «#».
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { safeHref, safeUrl } from './safe.js';

const http = ['http://sec.gov/x', 'https://sec.gov/x?a=1#b', 'HTTPS://SEC.GOV/', 'Http://a.cl'];
const relativos = ['empresa.html#AAPL', './visor.html', '/a/b?c=1', '#ancla', '//otro.com/x', ''];
const peligrosos = ['javascript:alert(1)', 'JavaScript:alert(1)', 'data:text/html,x', 'DATA:text/html,x', 'vbscript:x', 'file:///c:/x', 'mailto:a@b.cl'];

describe('safeHref', () => {
  it('deja pasar relativos y http(s)', () => {
    for (const u of [...relativos, ...http]) assert.equal(safeHref(u), u);
  });

  it('reemplaza cualquier otro esquema', () => {
    for (const u of peligrosos) assert.equal(safeHref(u), '#', u);
  });
});

describe('safeUrl', () => {
  it('solo deja pasar http(s)', () => {
    for (const u of http) assert.equal(safeUrl(u), u);
    for (const u of [...relativos, ...peligrosos, 'http:sin-barras']) assert.equal(safeUrl(u), '#', u);
  });
});
