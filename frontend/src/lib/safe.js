// Enlaces seguros: los hrefs vienen de JSON ajeno al código, así que solo se aceptan relativos o http(s).
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-01

// El navegador ignora los controles C0 y espacios iniciales y todo tab/CR/LF antes de leer el esquema; se revisa esa misma forma.
const comoLoLee = (u) => String(u).replace(/^[\u0000-\u0020]+|[\t\n\r]/g, '');

// Relativo o http(s): nunca javascript: ni data:.
export const safeHref = (u) => {
  const n = comoLoLee(u);
  return /^[a-z][a-z0-9+.-]*:/i.test(n) && !/^https?:/i.test(n) ? '#' : u;
};

// Solo http(s).
export const safeUrl = (u) => (/^https?:\/\//i.test(u) ? u : '#');
