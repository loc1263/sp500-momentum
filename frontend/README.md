# Frontend (Lit + esbuild)

SPA de Lit 3 (JavaScript) compilada con esbuild, sin npm ni paquetes que instalar. Los datos de cada página los genera el backend (`topwx site`, o el final de
`topwx pipeline`) en `public/data/<página>.json` y el resto de `public/` (`empresas/<TICKER>.json`, `tablas/`,
`visor/`, `desviacion/`, `panel/`, `evaluador.xlsx`); no se versionan (salvo `public/grafo/grafo.json`). Cada vista baja su JSON al abrirse.

El sitio lo arma el backend (`backend/src/web/`); desde `backend/`:

```
cargo run --release -- web             # arma frontend/dist
cargo run --release -- web --servir    # lo arma y lo sirve en http://localhost:4173 (Ctrl+C para terminar)
```

Opciones: `--dir ../frontend` (carpeta de la app), `--base <subruta>` (por defecto la variable `SITE_BASE`) y `--puerto` (de `--servir`).
esbuild es un ejecutable suelto de versión fija: la primera vez se descarga a `frontend/.esbuild/` y se verifica su SHA-512; con la variable
`ESBUILD` se usa otro. No hay recarga automática: tras cambiar `src/`, repetir el comando.

Las pruebas (`src/**/*.test.js`) corren en Chrome, Edge o Chromium sin abrir ventana; no hace falta Node.js. Con la variable `CHROME` se usa otro ejecutable:

```
cargo run --release -- web --probar
```

- Rutas: las mismas direcciones `.html` de siempre (`visor.html`, `empresa.html#AAPL`), así los enlaces que arma el backend
  siguen valiendo. El hash lleva el estado (ticker). La lista de páginas está en `src/pages.js` y la vista de cada una, con carga diferida, en `src/rutas.js`.
- `topwx web` compila `src/`, copia `public/`, inyecta la CSP y deja una copia de `index.html` por ruta y en `404.html`, para que abrir o
  recargar una dirección responda 200 en GitHub Pages.
- `topwx web --base <repo>` (o la variable `SITE_BASE`) publica bajo una subruta (GitHub Pages).
- `src/views`: una vista por página; `src/components`: cáscara (`AppShell`), tablas (`DataTable`...) y piezas sin estado (`basicos.js`);
  `src/controllers`: datos de página, detalle según el hash, estado en la dirección y ancho de columnas; `src/lib`: router, tema y lógica
  (tablas, Visor, desviación, grafo en canvas, enlaces). Las pruebas van junto al código (`*.test.js`) y usan `src/pruebas.js`, que
  no se publica: registro, comparaciones, funciones simuladas y utilidades para montar componentes. Cada archivo corre en su propio documento, sin `site.css`.
- `src/lib/grafico.js` y `src/components/GraficoSvg.js`: gráficos en SVG propios (puntos, líneas, barras y mapa de calor). Cada uno se describe con un objeto; el formato está
  documentado al comienzo de `grafico.js`. Los colores son variables de `site.css`, así cambian con el tema.
- `vendor/`: Lit y la fuente Inter, incluidos en el repositorio; versiones y cómo actualizarlas en [`vendor/README.md`](vendor/README.md).
- Los componentes extienden `Elemento` (`src/lib/elemento.js`): Lit sin shadow DOM y con `display: contents`, para que valgan los estilos globales.
- `src/styles/site.css`: estilos y temas; las reglas para móvil (≤ 640 px) están en los bloques `@media`. El sitio debe verse bien en PC y smartphones.
- Sin saltos de diseño: lo que carga tarde reserva su espacio (`scrollbar-gutter`, `.page` de alto mínimo con el pie al fondo, `thead.sin-datos` en las tablas,
  alturas mínimas en la cáscara, el detalle de Desviación y el panel del Grafo) y `ColumnasEstables` evita que las columnas se corran al paginar o filtrar.
