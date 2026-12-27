// Arranque de la app: estilos, raíz, router y comportamientos globales (enlaces, globo de ayuda, conejito).
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-01

import '../vendor/inter/inter.css';
import './styles/site.css';
import './styles/evaluador-completo.css';
import './app.js';
import { instalarConejito } from './lib/bunny.js';
import { instalarGlobo } from './lib/hint-pop.js';
import { instalarEnlaces } from './lib/links.js';
import { router } from './lib/router.js';
import { cargarVista } from './rutas.js';

router.iniciar(cargarVista);
instalarEnlaces(router);
instalarGlobo();
instalarConejito();
