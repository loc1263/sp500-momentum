// Pruebas de la búsqueda global: índice, orden por coincidencia, acentos y topes por tipo.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-03

import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { buscar, crearIndice } from './buscar.js';

const indice = crearIndice({
  grupos: [{ Label: 'Panel SP500', Links: [{ Label: 'Screening', Href: 'panel-screening.html' }, { Label: 'Empresas', Href: 'panel-empresas.html' }] }],
  empresas: [
    { simbolo: 'AAPL', nombre: 'Apple Inc.', sector: 'Tecnología' },
    { simbolo: 'MSFTX', nombre: 'Otra empresa', sector: 'Energía' },
    { simbolo: 'MSFT', nombre: 'Microsoft', sector: 'Tecnología' },
  ],
  gestores: [{ slug: 'warren-buffett', persona: 'Warren Buffett', nombre: 'Berkshire Hathaway' }],
});

describe('buscar', () => {
  it('sin consulta lista solo las secciones', () => {
    assert.deepStrictEqual(buscar(indice, '').map((e) => e.titulo), ['Screening', 'Empresas']);
  });

  it('el símbolo exacto va antes que los que solo empiezan igual', () => {
    assert.deepStrictEqual(buscar(indice, 'msft').map((e) => e.titulo), ['MSFT', 'MSFTX']);
  });

  it('ignora mayúsculas y acentos y busca en el nombre', () => {
    assert.deepStrictEqual(buscar(indice, 'TECNOLOGIA'), []);
    assert.deepStrictEqual(buscar(indice, 'micro').map((e) => e.titulo), ['MSFT']);
    const [{ tipo, href }] = buscar(indice, 'berkshire');
    assert.deepStrictEqual({ tipo, href }, { tipo: 'gestor', href: 'panel-cartera.html#warren-buffett' });
  });

  it('agrupa por tipo: secciones, empresas y gestores', () => {
    const r = buscar(indice, 'e');
    const tipos = r.map((e) => e.tipo);
    assert.deepStrictEqual(tipos, [...tipos].sort((a, b) => ['seccion', 'empresa', 'gestor'].indexOf(a) - ['seccion', 'empresa', 'gestor'].indexOf(b)));
  });
});
