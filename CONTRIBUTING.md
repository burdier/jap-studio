# Guía para contribuir a Jap Studio (Hay / Elevate)

¡Gracias por interesarte en colaborar! Jap Studio es un DAW nativo y de código abierto en **Rust + GPUI** diseñado para que producir, diseñar sonido, mezclar y colaborar ocurra en un solo lugar y sin fricción.

Esta guía explica **cómo está organizado el proyecto**, **por dónde empezar según tu experiencia**, **cuánto código y complejidad se admite en cada capa** (no es lo mismo un script Lua que el motor de audio en tiempo real) y **cómo enviar cambios fáciles de revisar**.

---

## 1. Filosofía en 60 segundos

Antes de escribir código, ten presentes los 5 pilares del [`README.md`](README.md):

1. **Plugins desde la base:** incluso `Volume` es un primitivo con el mismo contrato que una extensión.
2. **Componer, no duplicar:** los **componentes** ensamblan **primitivos** con IDs estables y parámetros direccionables.
3. **Mapeos reales:** MIDI Learn, automatización y LFOs afectan al DSP real aunque la interfaz esté cerrada.
4. **Acciones compartidas:** teclado, ratón, barra `:`, scripts Lua y servidor MCP llaman al **mismo controlador**. Nunca escondas lógica de negocio dentro de un `on_click`.
5. **Fronteras limpias:** el dominio musical es headless, el motor de audio no sabe qué es GPUI y el callback RT jamás reserva memoria ni hace E/S.

---

## 2. ¿Por dónde empezar? (Rutas por nivel de entrada)

No hace falta dominar DSP ni GPUI para hacer una aportación valiosa:

| Nivel | Qué puedes aportar | Dónde vive | ¿Compila GPUI? |
| --- | --- | --- | --- |
| **1 · Entrada rápida** | Herramientas MIDI en Lua, presets `Hay Acent`, plantillas de pistas, descriptores de componentes FX v2 | [`assets/scripts/`](assets/scripts/) | No (recarga en vivo) |
| **1 · Visual e idiomas** | Nuevos temas `.profile`, mejoras de traducción (ES/EN/PT/FR/JA), documentación y manual | [`assets/themes/`](assets/themes/), [`assets/locales/`](assets/locales/), [`docs/`](docs/) | No (chequeo en < 1 s) |
| **2 · Dominio y herramientas** | Lógica musical headless, acordes, escalas, persistencia `.loro`, host Lua, catálogo, explorador | [`src/musical/`](src/musical/), [`src/project/`](src/project/), [`src/scripting/`](src/scripting/), [`src/explorer/`](src/explorer/) | No (`--no-default-features`, compila en segundos) |
| **3 · Interfaz GPUI** | Componentes reutilizables (`knob`, `button`, `tree`, `curve_overlay`), vistas, atajos, UX | [`src/ui/components/`](src/ui/components/), [`src/ui/views/`](src/ui/views/), [`src/ui/`](src/ui/) | Sí (`daw-gpui`) |
| **4 · DSP y Motor RT** | Primitivos DSP (`[f32; 2]`), instrumentos, mezcla multipista, PDC, VST3, exportación offline | [`src/primitives/`](src/primitives/), [`src/devices/`](src/devices/), [`src/audio/`](src/audio/), [`src/instruments/`](src/instruments/) | Solo headless en `elevate` o completo con `daw-gpui` |

Para localizar rápidamente qué archivo toca cada funcionalidad existente, consulta el mapa **tarea → archivo** en [`docs/EDITING_GUIDE.md`](docs/EDITING_GUIDE.md).

---

## 3. Presupuesto de código por capa (cuánto se admite por módulo)

**No todas las capas se miden con la misma regla.** Un script Lua declarativo debe ser diminuto y legible de un vistazo; una vista GPUI puede ser más larga por su árbol de layout; y el motor de audio RT exige módulos cortos y estrictamente acotados porque cada línea extra multiplica el riesgo de clics, glitches o bloqueos en tiempo real.

> **Importante sobre los tests:** el presupuesto se mide **solo sobre líneas de producción**. Todo lo que vive debajo de `#[cfg(test)]`, en archivos `*tests.rs` o en [`tests/`](tests/) **no cuenta contra el límite**. Escribir buenos tests nunca se penaliza.

| Capa y rutas | Ideal (prod) | Tope para dividir | Por qué este presupuesto | Reglas clave de la capa |
| --- | :---: | :---: | --- | --- |
| **Scripts Lua declarativos** (`assets/scripts/{components,midi,tracks,hilos}/`) | `≤ 80` LOC | `150` LOC | Un script = una intención musical o un grafo declarativo. Ejemplos reales: [`filter.lua`](assets/scripts/components/audio/filter.lua) (27 LOC), [`accent.lua`](assets/scripts/tools/midi/accent.lua) (20 LOC). | Sin DSP en Lua, sin E/S externa, siempre sandboxed fuera de RT. |
| **Herramientas Lua interactivas** (`assets/scripts/tools/`) | `≤ 200` LOC | `320` LOC | Aceptan parámetros con formulario y transforman selecciones MIDI más ricas (ej. `chord_utility.lua`). | Si supera ~300 LOC o necesita rendimiento pesado, extraer el núcleo a Rust headless. |
| **Temas y locales** (`assets/themes/`, `assets/locales/`) | `20–80` LOC (temas) | Paridad 100% (locales) | Los temas `.profile` definen tokens puntuales; los JSON de idioma deben ser idénticos en estructura. | Mismas claves exactas en `es`, `en`, `pt`, `fr` y `ja`. |
| **Host Lua, Explorer, Catálogo y Acciones** (`src/scripting/`, `src/explorer/`, `src/catalog/`, `src/actions/`) | `≤ 250` LOC | `350` LOC | Son pegamento validado entre contratos: deben ser breves, predecibles y fáciles de auditar. | 100% headless (0 GPUI, 0 CPAL), límites acotados, errores con `Result`. |
| **Dominio musical, Proyecto `.loro` y P2P** (`src/musical/`, `src/project/`, `src/collaboration/`) | `≤ 350` LOC | `450` LOC | Concentran las invariantes del DAW (IDs estables, tiempo por ticks/frames, CRDT). | 0 GPUI, 0 CPAL, 0 `ui/` o `audio/`. Ediciones transaccionales y retrocompatibilidad `.loro`. |
| **Primitivos y Dispositivos DSP** (`src/primitives/`, `src/devices/`) | `≤ 400` LOC | `550` LOC | Incluyen matemáticas de señal, suavizado y curvas de respuesta. Si crece (ej. un sinte), dividir en submódulos (`osc`, `filter`, `mod`, `import`). | Bloques `[f32; 2]`, **0 asignaciones en RT**, anti-denormals, cobertura en [`tests/engine_qa.rs`](tests/engine_qa.rs). |
| **Motor de Audio RT e Instrumentos** (`src/audio/`, `src/instruments/`) | `≤ 300` LOC | `450` LOC | **La capa más estricta del repo.** Cada módulo debe poder revisarse entero en una pantalla mental para verificar seguridad RT. | **0 GPUI, 0 `malloc`, 0 locks, 0 E/S y 0 `panic!` en el callback RT.** Recursos preparados en worker y publicados vía `rtrb` + `Publication`. |
| **Controladores y componentes UI** (`src/ui/*.rs`, `src/ui/components/`) | `≤ 400` LOC | `550` LOC | Orquestan acciones entre la interfaz, el proyecto y el motor sin mezclar layout masivo. | Misma operación para teclado, ratón, `:`, Lua y MCP. Nunca usar timers GPUI para secuenciar notas. |
| **Vistas declarativas GPUI** (`src/ui/views/`) | `≤ 500` LOC | `700` LOC | El árbol declarativo de GPUI es naturalmente más verboso que el DSP. | Si pasa de ~700 LOC o mezcla estado + pintado, dividir en `<panel>/{header,body,controls}.rs`. |

### ¿Qué pasa con los archivos grandes heredados? ("Regla del Boy Scout")

Algunos archivos históricos del prototipo superan hoy estos topes (por ejemplo `src/ui/views/synth.rs`, `src/audio/synth.rs`, `src/ui/views/lua_component.rs`, `src/ui/views/fx_rack.rs` o `src/ui/history.rs`). **No hace falta refactorizarlos todos de golpe para contribuir:**

- **Archivos nuevos:** deben nacer dentro del presupuesto de su capa.
- **Archivos heredados:** si necesitas modificar uno, **no lo hagas crecer**. Extrae la nueva subvista, helper o subcontrolador a un módulo hermano limpio y deja el archivo original igual o más pequeño de lo que lo encontraste.

### Comprueba el presupuesto en menos de 1 segundo

```bash
# 1) Ver salud completa del repo (fronteras + tabla por capa + paridad i18n)
bash scripts/repo-health.sh

# 2) Ver solo los archivos que estás tocando en tu rama/PR
bash scripts/repo-health.sh --changed

# 3) Ver los archivos heredados prioritarios para dividir por capa
bash scripts/repo-health.sh --top

# 4) Verificación estricta de fronteras e i18n (también corre dentro de scripts/check.sh)
bash scripts/repo-health.sh --boundaries
```

---

## 4. Fronteras arquitectónicas innegociables

Estas fronteras se verifican automáticamente en [`scripts/repo-health.sh`](scripts/repo-health.sh) y [`scripts/check.sh`](scripts/check.sh):

- `src/musical/`, `src/primitives/`, `src/devices/` → **nunca** importan `gpui`, `cpal`, `rustysynth`, `crate::ui` ni `crate::audio`.
- `src/audio/` y `src/instruments/` → **nunca** importan `gpui` ni `crate::ui`.
- `src/catalog/`, `src/explorer/` y `src/scripting/` → **nunca** importan `gpui`, `cpal` ni `crate::ui`.
- `src/main.rs` → solo arranque; la app vive en `src/ui/`.
- **Dependencias nuevas (`Cargo.toml`):** abrir primero una discusión/issue antes de añadir un crate; validamos API, licencia compatible, peso de compilación y seguridad RT.

---

## 5. Levantar el entorno y verificar cambios

### Requisitos rápidos

- **Linux (Fedora / `gpui-dev` distrobox recomendado):** `pipewire-devel`, `clang-devel`, `alsa-lib-devel` y Rust stable (`edition = "2024"`).
- **Ubuntu / Debian:** dependencias listadas en [`.github/workflows/release.yml`](.github/workflows/release.yml) (`libpipewire-0.3-dev`, `libasound2-dev`, `libxkbcommon-dev`, `libxcb1-dev`, `libwayland-dev`, `libvulkan-dev`, `libfontconfig1-dev`, `clang`, `cmake`).
- **Windows:** Rust stable MSVC; o cross-compilación desde Linux con `bash scripts/build-windows.sh`.

### Comandos de verificación (del más rápido al más completo)

Elige primero el comando de tu capa para iterar en segundos, y ejecuta `scripts/check.sh` antes de abrir tu PR:

```bash
# 0) Instantáneo (< 1 s): fronteras, presupuestos de tus cambios y paridad de idiomas
bash scripts/repo-health.sh --changed

# 1) Rápido (solo biblioteca headless elevate: musical, primitives, devices, scripting, project)
#    ¡No compila GPUI! Ideal si no tocas src/ui/
distrobox enter gpui-dev -- cargo test --no-default-features --lib --tests --examples --locked

# 2) Suite de QA DSP y RT (0-alloc, anti-denormals, 44.1–192 kHz, null tests)
distrobox enter gpui-dev -- cargo test --no-default-features --test engine_qa --locked

# 3) Solo scripting y paquetes Lua
distrobox enter gpui-dev -- cargo test --no-default-features --test lua_packages --test lua_tools --test scripting --test hay_acent --locked

# 4) Tests focalizados de un módulo UI (ej. history, i18n, toolbar, project)
distrobox enter gpui-dev -- cargo test --bin daw-gpui ui::history --locked

# 5) Verificación completa obligatoria antes de abrir PR
distrobox enter gpui-dev -- bash -c 'cargo fmt --all && bash scripts/check.sh'
```

*(Si trabajas directamente en tu host Linux o Windows sin `gpui-dev`, omite el prefijo `distrobox enter gpui-dev --`.)*

Para probar la aplicación en desarrollo:

```bash
bash scripts/run.sh
```

---

## 6. Cómo hacer un buen Pull Request

1. **Un PR, un objetivo claro:** prioriza cambios comprensibles y revisables (idealmente 50–400 líneas lógicas por cambio; si el cambio es grande, sepáralo en commits atómicos: p. ej. *1. contrato headless*, *2. motor RT*, *3. vista UI*).
2. **Conserva contratos existentes:** IDs estables de pistas/clips/notas/FX, orden determinista de eventos y apertura de proyectos `.loro` guardados con versiones anteriores.
3. **Actualiza la documentación si cambia una frontera o capacidad:** añade o actualiza tu fila en [`docs/EDITING_GUIDE.md`](docs/EDITING_GUIDE.md) y, si aplica, [`docs/PROTOTYPE.md`](docs/PROTOTYPE.md).
4. **Tests con sentido:** prueba contratos, bordes y regresiones reales; no escribas tests que solo repitan línea por línea la implementación.
5. **Idioma y tono:** la documentación y mensajes visibles de código están en español (con traducciones en `assets/locales/` para la UI). Crítica siempre al código, nunca a las personas; explica el *por qué* de cada sugerencia.

### Formato sugerido de commits

Commits cortos, imperativos y con ámbito opcional:

- `fx: alternar modo serie/paralelo directamente en el contenedor`
- `undo: unificar Ctrl+Z global con temporizador de settle y sincronización DSP`
- `lua: añadir herramienta de inversión de acordes en tools/midi`
- `docs: añadir guía de contribución y presupuestos por capa`

---

## 7. Lecturas clave

- [`README.md`](README.md) — Filosofía fundamental y capacidades actuales.
- [`docs/EDITING_GUIDE.md`](docs/EDITING_GUIDE.md) — Mapa rápido **tarea → archivo**.
- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) — Fronteras y contratos del sistema.
- [`docs/LUA.md`](docs/LUA.md) · [`docs/LUA_AUDIO_COMPONENTS.md`](docs/LUA_AUDIO_COMPONENTS.md) · [`docs/LUA_TRACK_BATCHES.md`](docs/LUA_TRACK_BATCHES.md) — Contratos completos de scripting Lua.
- [`AGENTS.md`](AGENTS.md) — Reglas operativas compartidas por humanos y agentes de código.
