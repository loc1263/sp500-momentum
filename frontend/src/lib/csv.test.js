// Pruebas del CSV de las tablas de datos.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

import { describe, expect, it } from '../pruebas.js';
import { filasACSV } from './csv.js';

describe('filasACSV', () => {
  it('usa el valor crudo y, sin él, el texto, con BOM y saltos CRLF', () => {
    const filas = [{ Cells: [{ Text: '1', V: '1' }, { Text: 'AAPL' }, { Text: '+25,0%', V: '0.25' }] }];
    expect(filasACSV(['#', 'Ticker', 'Señal'], filas)).toBe('\ufeff#,Ticker,Señal\r\n1,AAPL,0.25\r\n');
  });

  it('entrecomilla comas, comillas y saltos de línea', () => {
    const filas = [{ Cells: [{ Text: 'Apple, Inc.' }, { Text: 'dice "hola"' }, { Text: 'a\nb' }] }];
    expect(filasACSV(['a', 'b', 'c'], filas)).toBe('\ufeffa,b,c\r\n"Apple, Inc.","dice ""hola""","a\nb"\r\n');
  });

  it('sin filas deja solo los encabezados', () => {
    expect(filasACSV(['x'], undefined)).toBe('\ufeffx\r\n');
    expect(filasACSV(['x'], [{ Cells: [{ Text: '' }] }])).toBe('\ufeffx\r\n\r\n');
  });
});
