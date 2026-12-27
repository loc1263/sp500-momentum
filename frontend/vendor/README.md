# Bibliotecas de terceros

Código de terceros que el sitio incluye sin npm: Plotly e Inter son los archivos oficiales sin modificar, y Lit es el paquete oficial reunido en un archivo. Cada uno conserva su licencia (en la cabecera o en `LICENSE`).

| Archivo | Versión | Licencia | Origen |
|---|---|---|---|
| `lit.js` | Lit 3.3.3 | BSD-3-Clause | Paquete `lit` de npm, reunido con esbuild (ver abajo) |
| `plotly-cartesian.min.cjs` | Plotly 4.3.1 | MIT | `https://cdn.jsdelivr.net/npm/plotly.js-cartesian-dist-min@4.3.1/plotly-cartesian.min.js` |
| `inter/` | Inter Variable 5.3.0 | OFL-1.1 | `https://cdn.jsdelivr.net/npm/@fontsource-variable/inter@5.3.0/` (`index.css` y `files/*-wght-normal.woff2`) |

Plotly lleva extensión `.cjs` porque es CommonJS: con `.js` esbuild lo trataría como módulo y no cargaría.

`lit.js` se genera en una carpeta temporal, fuera del repositorio, con el mismo ejecutable de esbuild del proyecto (sin Node ni npm). `entrada.js` contiene:

```js
export { LitElement, html, nothing, svg } from 'lit';
export { keyed } from 'lit/directives/keyed.js';
export { live } from 'lit/directives/live.js';
export { repeat } from 'lit/directives/repeat.js';
export { unsafeHTML } from 'lit/directives/unsafe-html.js';
```

Con `entrada.js` en esa carpeta, en Git Bash o Linux:

```
for p in lit@3.3.3 lit-html@3.3.3 lit-element@4.2.2 @lit/reactive-element@2.1.2; do
  n=${p%@*}; v=${p##*@}; mkdir -p node_modules/$n
  curl -sfL https://registry.npmjs.org/$n/-/${n##*/}-$v.tgz | tar xz --strip-components=1 -C node_modules/$n
done
<proyecto>/frontend/.esbuild/<versión>/esbuild entrada.js --bundle --format=esm --legal-comments=inline --outfile=lit.js
```

Las versiones compatibles de los otros tres paquetes están en `dependencies` de `https://registry.npmjs.org/lit/<versión>`.

Para actualizar los demás: bajar el archivo con la versión nueva en la dirección, reemplazarlo, corregir esta tabla, correr `topwx web --probar` y `topwx web --servir` (en `backend/`) y revisar el sitio.
La versión de esbuild y sus SHA-512 están en `backend/src/web/esbuild.rs`.
