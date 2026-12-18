// CSV de una tabla de datos/<página>.json: cada celda baja con su valor crudo (V) y, si no lo tiene, con su texto.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

const celda = (s) => (/[",\n\r]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s);

// Con BOM para que Excel lea bien los acentos. Las filas son las del JSON de la página: { Cells: [{ Text, V }] }.
export function filasACSV(encabezados, filas) {
  const lineas = [encabezados.map(celda).join(',')];
  for (const f of filas ?? []) lineas.push((f.Cells ?? []).map((c) => celda(String(c.V || c.Text || ''))).join(','));
  return `\ufeff${lineas.join('\r\n')}\r\n`;
}
