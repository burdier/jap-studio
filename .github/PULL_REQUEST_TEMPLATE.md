## Qué cambia y por qué

<!-- Describe en 2–4 líneas el problema que resuelve o la capacidad que añade este PR. -->

## Capa(s) tocadas

- [ ] Scripts Lua / Temas / Traducciones (`assets/`)
- [ ] Dominio musical / Proyecto `.loro` / P2P (`src/musical/`, `src/project/`, `src/collaboration/`)
- [ ] Primitivos / Dispositivos DSP (`src/primitives/`, `src/devices/`)
- [ ] Motor de audio RT / Instrumentos (`src/audio/`, `src/instruments/`)
- [ ] Interfaz GPUI (`src/ui/`)
- [ ] Documentación / Scripts (`docs/`, `scripts/`)

## Verificación

- [ ] `bash scripts/repo-health.sh --changed` revisado (sin romper fronteras y respetando el presupuesto de la capa; si se tocó un archivo heredado grande, no creció).
- [ ] `cargo fmt --all` y `bash scripts/check.sh` en verde.
- [ ] Si toca `src/audio/` o `src/primitives/`: sin asignaciones, locks ni E/S en el callback RT; `engine_qa` pasa.
- [ ] Si añade textos visibles de UI: claves actualizadas en los 5 idiomas (`assets/locales/*.json`).
- [ ] Si cambia una frontera o capacidad: actualizado [`docs/EDITING_GUIDE.md`](docs/EDITING_GUIDE.md).

## Notas para quien revisa

<!-- Capturas, pasos para probarlo manualmente o decisiones de diseño relevantes. -->
