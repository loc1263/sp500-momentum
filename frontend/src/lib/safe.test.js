// Pruebas de safe.js: qué enlaces se aceptan y cuáles se reemplazan por «#».
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { describe, expect, it } from '../pruebas.js';
import { safeHref, safeUrl } from './safe.js';

const http = ['http://sec.gov/x', 'https://sec.gov/x?a=1#b', 'HTTPS://SEC.GOV/', 'Http://a.cl'];
const relativos = ['empresa.html#AAPL', './visor.html', '/a/b?c=1', '#ancla', '//otro.com/x', ''];
const peligrosos = ['javascript:alert(1)', 'JavaScript:alert(1)', 'data:text/html,x', 'DATA:text/html,x', 'vbscript:x', 'file:///c:/x', 'mailto:a@b.cl'];

const disfrazados = [
  ' javascript:alert(1)', '\u0000javascript:alert(1)', '\u0001javascript:alert(1)', '\tjavascript:alert(1)', '\r\n javascript:alert(1)',
  'java\tscript:alert(1)', 'java\nscript:alert(1)', 'java\rscript:alert(1)', 'javascript\t:alert(1)', ' JaVa\nScRiPt:alert(1) ',
  ' data:text/html,x', 'da\tta:text/html,x', '\u0001VBScript:x', 'vb\nscript:x',
];

describe('safeHref', () => {
  it('deja pasar relativos y http(s)', () => {
    for (const u of [...relativos, ...http]) expect(safeHref(u)).toBe(u);
  });

  it('reemplaza cualquier otro esquema', () => {
    for (const u of peligrosos) expect(safeHref(u)).toBe('#');
  });

  it('reconoce el esquema aunque lleve espacios o controles que el navegador ignora', () => {
    for (const u of disfrazados) expect(safeHref(u)).toBe('#');
  });

  it('devuelve sin cambios los enlaces válidos, incluso con esos caracteres', () => {
    for (const u of ['#AAPL', 'empresa.html#AAPL', ' https://sec.gov/x ', 'ht\ttps://sec.gov/', ' empresa.html']) expect(safeHref(u)).toBe(u);
  });
});

describe('safeUrl', () => {
  it('solo deja pasar http(s)', () => {
    for (const u of http) expect(safeUrl(u)).toBe(u);
    for (const u of [...relativos, ...peligrosos, ...disfrazados, 'http:sin-barras']) expect(safeUrl(u)).toBe('#');
  });
});
