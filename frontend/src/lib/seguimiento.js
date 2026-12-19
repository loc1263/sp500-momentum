// Gráfico de la cartera de seguimiento del momentum contra el SPY, ambos en base 100 el día de inicio (datos y diseño para Plotly).
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-19

const AZUL = '#1f6feb';
const GRIS = '#888888';

export function curvaSeguimiento(curva) {
  const mode = curva.Dates.length < 2 ? 'markers' : 'lines';
  const serie = (name, y, color) => ({
    type: 'scatter', mode, name, x: curva.Dates, y, line: { color, width: 2 }, marker: { color },
    hovertemplate: `${name} %{y:.1f}<extra>%{x}</extra>`,
  });
  return {
    data: [serie('Cartera', curva.Portfolio, AZUL), serie('SPY', curva.Spy, GRIS)],
    layout: { xaxis: { type: 'date' }, yaxis: { title: { text: 'Valor (base 100 al inicio)' } }, hovermode: 'x unified' },
  };
}
