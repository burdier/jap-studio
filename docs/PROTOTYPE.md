# Estado del prototipo y siguiente incremento

El botón FX de un grupo procesa la suma de las pistas de audio e instrumentos del Arrangement. Play y Exportar comparten la ruta y compensan la latencia antes del rack del grupo y antes del máster. El kit de Drums Latex conserva su propio bus.

En Linux, al mezclar dos ramas del mismo rack, Play y Exportar alinean las ramas según la latencia que declara cada efecto VST3. Esto permite mezclar un 808 limpio con su copia saturada aunque una rama use anticipación (*lookahead*). Cuando un VST3 cambia su latencia durante Play, el mezclador actualiza en bloque los retardos entre pistas del Arrangement y conserva el transporte. Exportar prepara la compensación con el ajuste del plugin que se captura al pedir el máster. La cápsula `Mon` del transporte muestra la latencia real de monitorización en vivo (buffer E/S + ring + PDC del rack FX en ms).

Tejer EQ divide el bus de una pista WAV o instrumento desde **+ Banda**. El panel Tejer EQ permite seleccionar una banda desde el gráfico, su nombre o su fila Z. Arrastrar el separador derecho ajusta el ancho del módulo. Un doble clic restaura el ancho inicial. Cada fila admite FX y otro corte. El clip original controla el tiempo de todas las bandas. Los cruces comparten el rack de Play y Exportar y se guardan en Loro con los FX recuperables.

Para cruzar dos clips de audio solapados en la misma pista, selecciónalos con Ctrl+clic y pulsa **Crear cruce**. El deslizador **Centro del cruce** desplaza la transición dentro del tramo común durante Play. **Quitar cruce** recupera la suma original. El proyecto guarda el cruce por identidad de clip.

Mantén Ctrl+Mayús y arrastra verticalmente sobre una onda para ajustar su ganancia durante Play. Al señalar un solapamiento de audio en una pista, la regla inferior muestra el pico sumado en dBFS antes de los FX y su instante. Una marca lo sitúa en las ondas. Ctrl+clic en los clips fija la medición a su tramo común.

En el Arrangement, pasar el puntero sobre la onda de un clip muestra la fundamental estimada de ese tramo en Hz, la nota y su desviación en cents.

En Arrangement, Espacio inicia en el marcador de edición y detiene la reproducción. Al detener el transporte se libera el MIDI, los clips de audio salen con un fundido corto y el motor deja decaer las colas de instrumentos y efectos. Mayús+Espacio retoma la última parada. Los clips coincidentes se distribuyen en filas Z dentro de su pista. El control Z de la cabecera pliega o expande las filas. Al soltar o borrar un clip, cada participante que está en Play recibe el arreglo editado en el siguiente bloque disponible de su propio transporte.

Plan de visualizaciones por pista y rutas LFO: [VISUAL_MODULATION.md](VISUAL_MODULATION.md).

**PR-08 cerrado con alcance revisado:** el [perfil Lua musical live](LUA_LIVE_PROFILE.md)
define ciclo de vida, liberación de notas y medición. `LiveProcessor` prepara una
VM por instancia y el transpositor Lua cambia el tono. El host conserva `NoteId`
y devuelve NoteOff al tono correcto, incluso con notas repetidas sin ID. En fallo
libera destinos ya publicados y desactiva solo la instancia afectada. El worker
de Play puede transformar snapshots MIDI cuando se indica `HAY_LUA_PREPLAY_SCRIPT`;
los clips editables permanecen intactos. La [medición](LUA_LIVE_REPORT.md) y la
auditoría de `mlua` impiden anunciar Lua en el callback. El primer incremento
de PR-09 ya prepara [reglas Tejer](TEJER.md) en Lua y ejecuta solo una secuencia
acotada de selección por NoteOn durante la reproducción.

## Disponible

- **Suite extendida de FX nativos Rust DSP + curvas interactivas (0 asignaciones RT, 44.1–192 kHz anti-denormals)**:
  - **`Hay Transient`** (`hay.fx.transient`): modelador diferencial Attack/Sustain + Speed + Soft Clip + sidechain y curva envolvente interactiva.
  - **`Hay Saturator`** (`hay.fx.saturator`): 5 modos (`Soft Sine`, `Warm Tape`, `Hard Clip`, `Wavefold`, `Bitcrush`), oversampling 2×, DC blocker y Mix suavizado.
  - **`Hay OTT`** (`hay.fx.ott`): compresor multibanda de 3 bandas LR4 en fase (Upward + Downward) con Depth, Time y ganancia por banda.
  - **`Hay Utility Pro`** (`hay.fx.utility_pro`): Gain, Width Mid/Side (`0–200%`), Bass Mono LR4, Balance suavizado, inversión de fase L/R y DC Filter.
  - **`Hay Shaper`** (`hay.fx.shaper`): volume shaper / ducking rítmico sincronizado al compás (`set_transport_beat` en pistas y Bus Máster) con 5 curvas, fase y crossover LR4 solo graves.
  - **`Hay Disperser`** (`hay.fx.disperser`), **`Hay Mod`** (`hay.fx.modulation`, Chorus/Flanger/Phaser con Tempo Sync) y **`Hay Erosion`** (`hay.fx.erosion`, Sine FM / Noise / Wide Noise).
  - **`Hay Multiband Filter`** (`hay.fx.multiband_filter`): filtro multibanda de 3 bandas LR4 en fase con Cytomic ZDF SVF independiente por banda (`Thru/LP/HP/BP/Notch`), `Solo` (`All/Low/Mid/High`), `Mix` y curva analítica interactiva.
- **Automatización curva, Selector de Parámetros y Hay LFO gráfico**: segmentos de automatización con tensión curva (`Alt+arrastrar` y tirador central, persistido de forma retrocompatible en Loro), selector 2 columnas Componente → Parámetro con búsqueda y caché asíncrona VST3, y panel gráfico Hay LFO con mapeo en 1 clic (`Map`).
- **Hay Arp visual arrastrable, Reverse instantáneo (`R`), MIDI exclusivo para Pads y Vistas A/B/C**: arpegiador de barras horizontales drag-and-drop en Piano Roll con respaldo de acordes originales (`src/musical/arp.rs`), inversión instantánea de clips de audio con `R`, foco MIDI exclusivo `● MIDI → Pads` en Drums, y slots de layout `[A | B | C | Guardar]` + intercambio de lado (`⇄`) persistidos en `~/.jaybu.profile`.
- **Suite de QA integral del motor (`tests/engine_qa.rs`)**: 20 pruebas headless sobre las 15 primitivas nativas con verificador real `#[global_allocator]` de 0 asignaciones RT, null test Play vs Export, matriz de frecuencias `44.1–192 kHz` anti-denormals y detector de *zipper noise* / bypass bit-exacto.
- **Warp por clip de audio estilo Ableton (`Off | Re-Pitch | Beats | Complex`)**: estiramiento temporal no destructivo por instancia en el editor de audio (`Warp / Tono`) con estimación automática del BPM original del loop (`Auto`), botones rápidos `=DAW`, `:2`, `1×`, `×2`, seguimiento automático al cambiar el BPM del proyecto, compartido entre Play, preescucha y Exportar, y persistido en `.loro` (`src/audio/sample_warp.rs`).
- **Dinámica y Espacio estilo Ableton (`Hay Comp`, `Hay Limiter`, `Hay Echo`, `Hay Reverb`), Sidechain real y Monitoreo de Entrada Pro**:
  - **`Hay Comp`** (`elevate.dynamics.compressor` / `hay.fx.compressor`): modos `Peak` y `RMS`, Umbral, Ratio, Ataque, Release, Soft Knee, Makeup/Salida, Dry/Wet, ganancia y filtro pasa-altos de Sidechain, curva de transferencia interactiva y medidor de Gain Reduction (GR) en vivo.
  - **`Hay Limiter`** (`elevate.dynamics.limiter` / `hay.fx.limiter`): Ganancia de entrada, Techo (`Ceiling`), Release, lookahead seleccionable (`1.5 / 3.0 / 6.0 ms`) y medidor GR en vivo.
  - **`Hay Echo`** (`elevate.time.echo` / `hay.fx.echo`): delay estéreo con modos `Stereo`, `Ping Pong` y `Mid/Side`, modo **`Time | Sync`** sincronizado al BPM del DAW (`1/16` a `1/1` con puntillo y tresillos por canal L/R) o milisegundos libres (`1–2000 ms`), Feedback, filtros HP/LP en el lazo, saturación de cinta (`Drive`), modulación (`Wobble`), Dry/Wet y visualizador interactivo de repeticiones.
  - **`Hay Reverb`** (`elevate.space.reverb` / `hay.fx.reverb`): reverb algorítmica estéreo FDN Hadamard de 8 canales con modo **`Time | Sync`** (Pre-Delay `Off / 1/64..1/8` y Decay `1/4..8c` sincronizados al BPM, o `ms`/`s` libres), Tamaño, Difusión, Low/High Cut, Damping, modo **`Freeze`** infinito, Dry/Wet y visualizador interactivo de envolvente.
  - **Sidechain real (`Audio From: Off | Drums | Pista …`)**: enrutado sin reservas ni bloqueos en `Mix::render_block` (latencia 0 desde Drums o pistas fuente), persistido en `.loro`, compartido entre Play RT y Export offline, y disponible tanto para `Hay Comp` como para **plugins VST3 de terceros** mediante el bus auxiliar de entrada #2 (`activateBus` + `sidechain_input`).
  - **Monitoreo de Entrada en Vivo (`MON: Off | IN | AUTO`)**: captura la interfaz de audio mediante ring buffer lock-free (`rtrb`) con control adaptativo de deriva, enruta la señal en vivo por toda la cadena FX de la pista monitoreada (nativos y VST3) más su volumen y paneo sin necesidad de grabar ni dar a Play (`MON`/`IN`/`AUTO` en cabecera de pista, cápsula `Mon` con vúmetro y lectura de latencia real en ms en transporte, y comandos `:mon`, `:mon.auto`, `:mon.off`).
- **Modulación LFO lock-free (v0.9.0)**: `src/musical/modulation.rs` define fuentes LFO con identidad estable (`ModSourceId`), 6 formas de onda (`Sine`, `Triangle`, `SawUp`, `SawDown`, `Square`, `SampleAndHold` determinista), velocidad libre en `Hz` o sincronizada al BPM (`4bars..1/32`), polaridad `Bipolar`/`Unipolar` y rutas hacia Volumen, Pan, envíos Return, parámetros FX (con escalado logarítmico automático vía `AudioControl`) e instrumentos VST3. Se compila por pista fuera de RT, se evalúa de forma determinista y sin bloqueos en Play y Exportar, se guarda en `.loro`, muestra insignia `〜 LFO` en cabeceras de pista y se controla por comandos (`:lfo.add`, `:lfo.rate`, `:lfo.shape`, `:lfo.depth`, `:lfo.polarity`, `:lfo.remove`, `:lfo.list`).
- **Buses auxiliares Send / Return (FX)**: las pistas pueden enviar señal post-fader (`0–100%`) a uno o varios buses Return (`:return` o menú de pista / Mixer). `Mix::render_block` procesa en 3 fases deterministas (hojas → grupos → returns) con actualización sin bloqueos (`Publication`) durante Play, soporte *Solo Safe* para buses Return, exportación offline y persistencia en Loro (limpiando envíos huérfanos al borrar un Return).
- **Mapeo unificado de parámetros y Automatización (Fases 1 y 2)**: `MidiBindTarget` y `AutomationParam` direccionan por IDs estables (`TrackId`, `FxId`, `InstrumentId`) volumen, pan, envíos Return (`Send`), parámetros de FX Lua/Hay (`FxParam`) y parámetros VST3 (efectos e instrumentos, `InstrumentParam`). El motor VST3 expone `last_touched()` global, `list_parameters()` y `set_parameter()` bidireccional sin bloquear RT (`:learn.vst`, `:auto.vst`, botones *MIDI Learn* y *⚡ Automatizar último VST3*). **Configuración → MIDI Learn** (`:midi.map` / `:learn.list`) permite inspeccionar todos los enlaces con nombres reales, ajustar rango `min/max`, invertirlo y desvincular controles concretos. Las curvas y enlaces se guardan/restauran en `.loro`.
- **Freeze / Unfreeze de pistas**: congelado pre-fader / post-FX en segundo plano a WAV 32-bit float (`:freeze`, `:unfreeze`, menú contextual de pista o insignia `❄` en cabecera). Durante Play la pista congelada libera la CPU de su instrumento y su rack FX conservando vivos volumen, pan, mute, solo, automatización, grupo y envíos Return.
- **Export Pro (LUFS / True Peak)**: medición EBU R128 (`ebur128`) al exportar máster o stems con reporte final (`LUFS-I`, `dBTP`, `LRA`, ganancia y reducción del limitador) en el diálogo y la barra de estado; normalización de sonoridad objetivo en 2 pasadas con RAM acotada (`-lufs -14|off`), limitador True Peak 4× con lookahead compensado sin perder frames (`-tp -1|off`), presets rápidos en «Exportar audio» y persistencia en `EXPORT_DEFAULTS`.
- **Flujo de creación profesional en Tracks, Arrangement, Fades/Crossfades y Piano Roll**:
  - **Fades y Crossfades visibles y sincronizados**: las curvas activas de Fade In/Out permanecen siempre visibles sobre la onda y atenúan visualmente el dibujo de la waveform, los tiradores tienen zona amplia (11 px) y cursor propio sin chocar con el recorte, el recorte de bordes reancla los fades sin romperlos, `Ctrl+clic` unifica multiselección de audio + detección de cruce, las curvas **X** del crossfade se dibujan sobre el solapamiento y el menú contextual del clip ofrece **Crear / Quitar cruce (Crossfade)** y **Quitar Fade In / Out** en 1 clic.
  - **Edición en vivo sin cortar Play**: insertar, mover, alargar, duplicar, borrar, mutear, cambiar velocity/CC/MPE o cambiar de clip en Piano Roll y en Arrangement publica al motor RT vía `publish_clip_edit()` sin detener el transporte.
  - **Piano Roll ágil**: redimensionado simultáneo de múltiples notas seleccionadas (acordes), transposición con `↑/↓` (±1 st) y `Shift+↑/↓` (±1 octava), desplazamiento temporal con `Alt+←/→`, clonado rápido con `Alt+arrastrar` y borrado instantáneo con clic derecho sobre una nota.
  - **Arrangement y Tracks sin fricción**: doble clic en espacio vacío del carril crea un clip MIDI de 4 compases y abre el Piano Roll; `Alt+arrastrar` sobre cualquier clip (audio o MIDI) lo clona in situ; arrastrar el borde inferior de una cabecera de pista cambia su altura en vivo (doble clic restablece); doble clic en el nombre renombra la pista; y pie rápido `+ Pista | + Synth | [+]`.
- **Flujo de trabajo, Transporte, Drums y Piano Roll**:
  - Navegación directa por pestañas (`Arrangement F1`, `Drums F2`, `Mixer F3`), breadcrumb vivo, dock inferior con pestañas y paleta de comandos (`:` / `Ctrl+P`) siempre accesible sin modo Vim.
  - Doble clic sobre espacio vacío de la cabecera de pista abre su instrumento asociado (editor nativo VST3 o editor acoplado).
  - Transporte con **Tap Tempo** (`TAP` junto al LCD y `:tap`), contador `Mic` de ancho fijo, y temas de alto contraste **Cyberpunk Studio** y **Daylight Studio** persistidos en `~/.jaybu.profile`.
  - Vista **Drums** con estado inicial limpio hasta soltar/cargar la primera muestra o un preset `.haykit`, barra adaptable (`flex_wrap`) con paginador de compases (`1c | 2c`, páginas, `Seguir` y cero scroll horizontal), matriz `Canción` estilo Hydrogen (punto LED central sin borde), **Swing por patrón (`0–75%`)**, edición rápida en cada pad (**rueda**: velocity, **Shift+rueda**: probabilidad `5–100%` evaluada por vuelta en RT, **Alt+rueda**: pitch `±24 st`) y **Guardar/Cargar kit completo (`.haykit`)** (`:kit.save`, `:kit.load`, `:drum.swing`).
  - **Piano Roll** con pestaña **Acordes (Hay Chord)** responsive (4 cuadros visibles lado a lado sin recorte) y encuadre automático `RollViewport::for_clip` (~4 compases y ~22 semitonos legibles al abrir o reiniciar vista).

- Pulsar un WAV en el Arrangement abre su editor a la izquierda. El WAV conserva EQ de campana y operaciones de rango por instancia en Loro y en la sesión compartida. Al seleccionar un clip MIDI, el piano roll se abre debajo del Arrangement. La afinación por clip admite ±24 semitonos y ±100 cents, conserva la duración y se escucha también al exportar. La selección, el zoom y el transporte de preescucha (pausa, volver al inicio y bucle del rango) son locales.

- Los instrumentos VST3 con editor X11 abren en una ventana separada, incluso en una sesión Wayland.
  Las teclas musicales llegan al controlador de Hay mientras el plugin tiene el foco.
- **Pitch MPE** edita curvas por nota en el piano roll. Se guardan en el proyecto
  y se reproducen mediante pitch bend por canal en VST3 con mapeos independientes.

- **PR-09, Tejer:** **Tejer pistas seleccionadas** agrupa los
  instrumentos elegidos y activa el reparto de notas desde la interfaz. Una
  secuencia por Hilo, editada desde su menú y representada en el documento musical, cambia
  el orden entre 2–16 ramas. Una regla Lua global cargada al abrir sigue siendo opcional. Se aplica tanto
  al MIDI en vivo como a clips del grupo preparados para Play. El archivo de
  ejemplo y los límites están en [Tejer](TEJER.md). La entrada
  MIDI física conserva el canal para devolver NoteOff a la rama de cada pulsación,
  incluso en capas con varios canales que tocan la misma nota.
  El registro live tiene un límite de 4096 notas pendientes, libera sustain al
  retirar una rama y reanuda tras Stop o AllNotesOff si se alcanza el límite.
  Borrar una rama durante Play conserva su cola sin detener el resto. El
  reparto de clips cambia al volver a pulsar Play.
  Un clip puede elegir **Salida MIDI → Hilo** desde su menú; conserva su carril
  y puede dirigirse a cualquiera de varios Hilos. El destino se guarda por
  TrackId en el documento y se aplica en Play y exportación.

- **PR-07, recorrido fijo cerrado:** agrupa dos pistas con instrumento, abre el menú del
  grupo y elige **Hilo · capas** o **Hilo · round robin**. Inserta un clip MIDI en
  el grupo o activa su botón MIDI. Las pistas hijas conservan nivel, pan y FX;
  round robin alterna NoteOn y devuelve cada NoteOff a su rama original. En Play
  suenan mediante el transporte y la salida comunes. El modo se guarda en Loro y
  también puede declararse con `hilo.mode` en un lote `track.script`. Quedan
  disponibles en Track FX para seleccionar, silenciar y cambiar nivel. El plan
  de puertos tipados rechaza rutas sin dos instrumentos distintos antes de
  publicarlas. Quedan pendientes las topologías arbitrarias y la creación de
  instrumentos mediante Lua.

- **Hay Chord:** cuatro cuadros iniciales para construir una progresión antes de
  insertarla; cada uno puede sonar mientras se pulsa y tiene inversión ▲/▼.
  Compás/Tiempo decide la distancia entre cuadros según la firma actual. La
  inserción aplica el plan completo sobre una copia del clip, desde la unidad que
  contiene el cursor. `musical/chord` prepara notas en ticks y pares MIDI de audición
  para reutilizarlos en un secuenciador posterior; no crea otro transporte.

- **Entrada MIDI por pista:** el botón **MIDI** de cada cabecera activa esa pista como
  destino de teclado y controlador físico. Se pueden activar varias pistas a la vez;
  desactivar una libera solo sus notas. Sin pistas activadas, la entrada sigue la pista
  seleccionada, también con su editor de instrumento abierto. Los controles de ratón
  ajustan parámetros sin cambiar el destino MIDI. Cada inserción de Hay Piano
  conserva una instancia y un ID propios, incluso dentro de un Hilo. La
  exportación de clips de Hilo ya mezcla instancias separadas de Hay Piano o Hay
  Sampler por rama, también como stems. Varios pianos en pistas ordinarias y
  las ramas con VST3 siguen rechazados explícitamente hasta ampliar el render offline.

- **MIDI en vivo durante Play:** el piano SoundFont y Hay Sampler se suman al WAV
  en el motor compartido, incluso si su pista no tiene clip MIDI. Tocar una nota
  no detiene Play; fuera de Play sigue la audición individual.

- **PR-06, tercer incremento:** los VST3 cargados en varias pistas participan en
  Play con un solo transporte y salida, junto a WAV, MIDI interno y FX. Se usa el
  mismo procesador editado en vivo: el stream de audición se silencia durante Play
  y vuelve en Stop. MIDI en vivo entra por una cola acotada. Seek y loop liberan
  notas, y la cola final se acota; PDC, exportación y estado persistido siguen pendientes.

- **PR-06, cuarto incremento:** `vst3.script` recibe una acción Lua tipada por
  TrackId/FxId para cargar instrumento o efecto y configurar nivel, pan, nombre o
  bypass del host. Revalida la revisión antes de delegar a los mismos controladores
  de carga y FX. La prueba determinista cubre IDs, conexión y rechazo de campos
  o destinos inválidos. [Uso y límites](VST3_LUA.md).

- **PR-06, primer incremento:** los FX VST3 en Play reciben posición absoluta,
  BPM, compás y ciclo del transporte común. Seek y loop actualizan el contexto por
  bloque.

- **PR-06, segundo incremento:** cada pista MIDI puede conservar su propio VST3,
  editor y cadena FX. El foco MIDI y NoteOff usan su ID; al borrar una pista se
  retira la instancia y un cambio de salida recarga las restantes en serie.
  La audición todavía usa streams individuales.

- **PR-05 completo en Arrangement/Session:** Play mezcla clips WAV y MIDI en los
  buses de pista antes de FX, nivel y pan; Session suma la percusión provisional
  en la misma salida y transporte. `:sa` inserta samplers independientes con muestra
  y parámetros propios. La prueba de mezcla usa dos muestras distintas y un WAV.
  La audición live conserva su adaptador individual y el piano aún tiene una instancia.

- **PR-05, cuarto incremento:** entrada de teclado y MIDI físico despachada por
  el ID del destino, con NoteOff dirigido al instrumento original. Cambio de foco
  y Stop descartan liberaciones tardías; el ratón libera la instancia que pulsó.

- **PR-05, tercer incremento:** plan MIDI de varios clips/pistas con eventos absolutos,
  offsets por bloque y destino por instancia. Las voces preparadas los renderizan
  en el frame correspondiente, también con particiones distintas. Seek libera notas
  activas sin reconstruir las sostenidas. Play de la UI ya prepara esas voces en
  el worker y las conecta al mezclador WAV.

- **PR-05, segundo incremento:** conjunto de voces preparadas por `InstrumentId`,
  con despacho de comandos y suma de audio en bloques; el adaptador de audición
  usa ese conjunto con una voz. Prueba sin dispositivo de dos sintetizadores
  independientes. La UI conserva una instancia de piano; los samplers ya son
  independientes por pista.

- **PR-05, primer incremento:** `audio/piano/voice.rs` separa el estado de síntesis,
  canal y patrón del adaptador CPAL existente. El audio y el comportamiento de la
  audición permanecen iguales. La conexión con el stream de PR-04 se completó
  en el quinto incremento.

- **PR-04, cuarto incremento:** reloj `musical::time::Transport` compartido por
  todos los clips de audio. Durante Play, las reglas de compases y de tiempo permiten saltar
  a otra posición. Seleccionar clips en los carriles mantiene la reproducción.
  `transport.seek <negras>` también salta durante Play;
  Home y ⏮ comparten la operación de volver a cero. `transport.loop <inicio> <fin>`
  define el rango, `transport.loop off` lo desactiva y el botón **↻ Audio** alterna
  el loop de todo el arreglo. Stop conserva el frame observado como cursor de edición.
  Pedidos publicados fuera de RT; la UI espera su confirmación antes de dar por finalizado
  un stream. Loop se divide en segmentos exactos, incluidos loops de un frame.
  Los FX Lua se preparan por frecuencia real y una preparación cancelada no altera
  la variante activa. VST3 con frecuencia incompatible rechaza el arranque de la mezcla.
  Fuentes inmutables durante Play; cambios de clips requieren detener/reproducir.
  Loop global de audio, sin mezclar aún MIDI/Session; no cambia el loop individual de clips.

- **PR-04, tercer incremento:** resolución común headless de mute/solo/nivel/pan.
  Prueba de audio cubre mute, múltiples solos, mute sobre solo, nivel, balance y
  reordenación sin cambiar los destinatarios por TrackId. La UI usa esa resolución.

- **PR-04, segundo incremento:** Play en contexto de audio mezcla los clips de
  Arrangement en un stream. Suma por pista antes de FX y protección única en master.
  Recursos preparados en worker; Stop o cambios durante preparación cancelan el arranque.
  Ganancia de clip antes de FX; nivel/pan/rack direccionados por TrackId.
  Prueba manual: dos WAV en pistas distintas desde el mismo beat, seleccionar audio,
  colocar cursor al inicio y Play. Deben oírse ambos; el filtro de una pista deja
  intacta la otra. El usuario confirmó reproducción de dos WAV. MIDI/Session siguen
  separados; loop/seek se añaden en el cuarto incremento.

- **PR-04, primer incremento:** fuente de clip extraída de CPAL y usada por el
  reproductor actual. Render por frames absolutos, recortes y buffers ya remuestreados;
  pruebas sin dispositivo. El segundo incremento conecta estas fuentes a una salida compartida.

- **Hay Filter (PR-03B):** paquete Lua v2 con SVF FunDSP nativo LP/HP/BP, frecuencia
  logarítmica, Q, selector y curva de respuesta en Track FX. Controles, bypass y
  duplicación por instancia; sin LFO/Drive/Mix. Los clips MIDI aplican los FX
  de su propia pista durante reproducción/carga; al volver a notas en vivo, el
  piano compartido recupera la ruta de su pista asignada. Prueba interactiva pendiente.
  PR-04 prepara el FX a la frecuencia real del stream, incluida Auto. [Contrato y uso](LUA_AUDIO_COMPONENTS.md#incremento-pr-03b-hay-filter-y-kit-v2).

- **Componentes de audio Lua** (PR-03): `[+]` inserta Hay Double Volume en Track FX.
  El grafo estéreo de primitivas Volume se valida fuera de audio y procesa en el
  rack FX existente; macro, comando `fx.parameter`, bypass, duplicación y recarga
  explícita conservan instancias independientes. Pruebas headless de sonido y
  recarga; el usuario confirmó funcionamiento y estilo en la aplicación, sin
  registrar pasos ni mediciones de audición. El rack prepara el suavizado a la
  frecuencia real de salida desde PR-04. Export offline y
  persistencia global de UI siguen pendientes. [Uso](LUA_AUDIO_COMPONENTS.md).

- **Lotes Lua de pistas** (PR-02): `track.script 'archivo.lua'` y
  `track.template.two` desde comandos o `[+]` crean/configuran pistas en una
  confirmación local. Snapshot con revisión, handles, niveles, panorama y cadenas
  Hay Utility; validación estructural compartida con `TrackEdit` y Loro. Un fallo
  de referencia, FX o revisión descarta el lote; clips, foco y MIDI Learn se
  remapean por identidad. `ProjectDoc` se valida como candidato, todavía sin
  conexión persistente de UI, mezcla/audio en el esquema, red ni undo/redo global.
  [Uso y límites](LUA_TRACK_BATCHES.md).

- Las asignaciones de iconos y comandos personalizados del Transporte y Piano Roll se
  guardan en `~/.jaybu.profile` y se restauran al abrir el DAW.

- **Paquetes Lua v1 en catálogo y formulario** (PR-01, commit 4):
  `midi.tools.reload` publica la carga completa desde un worker; `midi.tool <id>`
  abre parámetros, y con todos los valores ejecuta la herramienta. `[+]` y las
  sugerencias usan la misma invocación. Una recarga fallida conserva el registro;
  una válida invalida formularios anteriores, mientras los trabajos enviados
  conservan su fuente. Sandbox y validación MIDI compartidos; cambios concurrentes
  del clip, bloqueo o arrastre descartan el resultado. Acentuar y Subdividir se
  distribuyen como paquetes; los alias anteriores siguen disponibles antes de la
  primera recarga correcta. Sin dependencias añadidas. [Uso](LUA.md#herramientas-registradas).

- **Fundamentales MIDI a acordes**: paquete Lua que añade terceras y quintas diatónicas
  a las raíces seleccionadas según la escala activa del piano roll. Conserva instrumento,
  expresión, inicio y duración; el host valida las notas y asigna sus IDs. Requiere
  `:midi.tools.reload` y una selección explícita. [Uso](LUA.md#herramientas-registradas).

- **Hay Acent**: presets Lua Pulso, Alternado, Creciente y Clic 4/4, ejecutables
  sobre el clip MIDI con `midi.script`/Lua… sin recompilar. El clic transforma cuatro
  notas existentes en una guía a negras; usa el instrumento de la pista, sin
  metrónomo global. [Uso y límites](LUA.md#hay-acent).

- Acción **Nota general…** desde `[+]`, `:note` o `:note.edit`. Abre el mismo apunte
  multilínea para editarlo y guardarlo en los datos del usuario (`hay-daw/general-note.md`);
  no queda atado a una pista o proyecto. Ctrl+Enter guarda y Esc cierra.

- Subdivisión MIDI desde el paquete recargable `hay.midi.subdivide`; el alias y los
  gestos del piano roll conservan selección explícita, IDs, mute y selección de
  fragmentos. Si no hay un paquete registrado, queda disponible la implementación
  integrada anterior, incluida su vía inmediata para selecciones pequeñas.

- `f` en Normal amplía el panel con foco (piano roll, Arrangement, instrumento,
  Track FX o explorador) y otra pulsación restaura el layout sin cambiar anchos ni
  divisiones. Esc restaura el panel acoplado; F11, botón Ampliar y acción
  `view.maximize` también funcionan sin Vim. En ventanas GPUI separadas se alterna
  la maximización nativa. Sin ventanas nuevas ni copias del editor.
- Configuración → Atajos ofrece Navegación Vim, con acción `vim.toggle` en `[+]`
  y `:vim.toggle` / `:vim toggle`. Se persiste `VIM_ENABLED` en el perfil existente.
  Al desactivar Vim se cancelan `dd` y el modo/comando pendiente; flechas, Delete,
  ratón, atajos de herramientas, controlador MIDI y transporte siguen disponibles.
  El indicador cambia a VIM OFF; se reactiva desde la UI sin necesitar `:`.

- Hay Spectrum insertable desde `[+]` o `:fx.spectrum`, con identidad por nodo y
  múltiples inspectores en Track FX. Comparación antes/después de VST3, reordenamiento,
  serie/paralelo, duplicación y bypass mediante el árbol existente. El mismo componente
  del piano ofrece espectro, onda estéreo, espectrogramas log/lineal y peak/RMS.
  RealFFT existente, sin dependencias nuevas. Análisis fuera de RT; captura solo con
  Track FX visible. Posición/nombre/bypass se guardan con el proyecto; modo e historial
  pertenecen a la sesión. Pendientes buses de grupo, audición de patrón de percusión,
  cabeceras/mixer y modulación LFO. Ver [VISUAL_MODULATION.md](VISUAL_MODULATION.md).

- VST3 genérico: catálogo por metadatos de fábrica en proceso separado, clases de
  instrumentos y efectos, entrada/salida estéreo, editor original y efectos en el
  árbol existente (serie/paralelo, bypass, orden y eliminación). Cathar Restore de
  Windows instalado mediante yabridge y procesando audio de diagnóstico. Acciones
  `fx.vst3.load/editor`. Sin nuevas dependencias. Compilación y diagnóstico manual,
  sin suite de tests; límites de export/estado/duplicación/grupos en [VST3.md](VST3.md).

- Arrangement y piano roll alternan un fondo tenue por compás, con divisiones y
  números más claros. Componente compartido, adaptado al tema y la firma de compás;
  mantiene la alternancia al desplazar y hacer zoom, sin cambiar notas ni snap.
- Las reglas musicales del Arrangement y piano roll añaden números al acercar: compás (`2`), pulso
  (`2.3`) y ticks dentro del pulso (`2.3.480`, media negra en 4/4). Las líneas tienen
  jerarquía de contraste y longitud, separación mínima y las mismas posiciones en
  regla/rejilla; el scroll conserva su numeración absoluta. Comparten cálculo, estilos y
  etiquetas; en piano roll las subdivisiones respetan la rejilla elegida. No modifica el snap.
  Funciona acoplado y en ventana separada. Verificación completa con `scripts/check.sh`
  correcta; revisión visual/interactiva pendiente.

- Daynight Studio: variante oscura de Daylight Studio, con paneles diferenciados,
  texto claro y acentos mates. Disponible en Apariencia y mediante `THEME=daynight`;
  conserva dimensiones, controles y contraste de selección del usuario.

- Los 16 temas integrados usan acentos desaturados y superficies más neutras.
  Obsidiana adopta grises de estudio inspirados en REAPER; Cyberpunk Studio conserva
  su familia violeta/rosa. Notas con halo discreto y clips con bordes del tema, sin
  coral fijo. Selección, avisos y tiradores siguen diferenciados. Los perfiles con
  colores personalizados conservan prioridad; volver a elegir el tema aplica la paleta.

- `[+]` → Instrumentos carga Pianoteq VST3 mediante yabridge en background. Una instancia
  por pista MIDI, fila en Track FX, MIDI en vivo y clips con scheduler existente, mezcla de
  pista y salida principal estéreo. Comandos `instrument.vst3.load/remove`. El acceso
  del escritorio usa el Wine del host desde gpui-dev. Carga/síntesis real comprobadas;
  editor original VST3 abierto desde Track FX. Bitstream Vera instalada para corregir
  textos ausentes bajo Wine; falta revisar el dibujo tras recargar el plugin.
  Estado/presets, automatización Lua de parámetros internos y exportación VST3
  pendientes. [Alcance](VST3.md).

- M activa/desactiva el controlador también desde OFF. El icono asignado a teclado MIDI
  muestra ON/OFF y fondo activo desde el mismo estado que el instrumento.
- Shift + arrastrar dentro del cuerpo de clips de audio o MIDI desplaza su contenido
  sin mover pista, inicio ni duración; reutiliza `trim_start`/`trim_len`, sin modificar
  la fuente. Desplazamiento continuo, acotado a la fuente y respetando bloqueo. Si el
  clip muestra toda la fuente hay que recortar antes un borde; el estado lo indica.
  Cabecera y Ctrl-selección conservan sus gestos. Validación: compilación sin tests.

- Instrumento/FX: MIDI del ordenador activo tiene prioridad sobre atajos de árbol y
  explorador; Espacio comparte Play/Stop en editor y ventana separada. Cambiar el foco
  a FX no libera notas si el destino MIDI sigue siendo el mismo. La ventana separada
  también drena MIDI físico. Formularios/menús y campos de texto conservan sus teclas.
- Playhead visual interpolado entre publicaciones del audio, extrapolación máxima de
  80 ms y reinicio inmediato en Stop, saltos y vueltas del loop. Cursor de edición
  con convergencia breve; Play sigue usando la posición exacta elegida. Dibujo compartido
  entre regla, Arrangement y piano roll. Validación: compilación; pendiente revisión
  visual/interactiva por el usuario.

- Configuración → Audio: driver disponible, entrada/salida por ID CPAL, pareja física de
  salida, canal mono de entrada, frecuencia y buffer admitidos, estimación por bloque,
  tono de prueba y medidor. `:list device` lista interfaces; `:use device 2` selecciona
  y guarda una salida (`:use device input 2` selecciona entrada). `:use device` abre el
  panel y enfoca el selector. Borrador/Aplicar/Revertir; valores `AUDIO_*` persistidos en el perfil.
  Select compartido de Kit con búsqueda y menú flotante (sin desplazar el panel),
  Tab/Shift-Tab y navegación de opciones. Interfaces ocupadas o con error de consulta
  permanecen visibles. Backend PipeWire nativo habilitado para compartir la interfaz
  con Linux. Salidas hermanas seleccionables por nombre real (SSL Line Outputs
  1/L + 2/R y Line Outputs 3 + 4), con canales locales por endpoint. Los perfiles ALSA
  existentes se conservan y ofrecen cambio explícito a PipeWire desde Audio.
  Verificado en SSL: stream silencioso de ocho segundos en 3/4 (765952 muestras)
  mientras 1/L + 2/R seguía RUNNING en Linux; ambas salidas RUNNING simultáneamente,
  sin errores durante el stream. No equivale a una comprobación auditiva.
  Piano, sampler, percusión y clips comparten esta selección. Los archivos se remuestrean
  con SoXR fuera de UI/RT cuando corresponde. La entrada sirve al medidor; grabación a
  pistas y monitorización todavía pendientes. Comprobado mediante compilación; falta
  comprobación auditiva con la interfaz física del usuario.

- Modo `:` con sugerencias visibles del catálogo y alias. `↑/↓` eligen, Tab completa,
  Enter ejecuta el texto o la selección explícita, Esc cancela y clic completa. Los
  comandos que requieren parámetros abren el formulario existente. Funciona en la
  ventana principal y en el piano roll separado. Validación: compilación.

- Lua 5.4 mediante `mlua` para transformar notas del clip MIDI activo fuera de la UI y
  del hilo de audio. El formulario `[+]` acepta un archivo Lua; `:midi.script` hace lo
  mismo, y **Lua · acentuar notas** / `:midi.script.accent` / acción de catálogo **Lua · acentuar notas** prueban un
  ejemplo integrado; el botón **Lua…** abre un archivo propio. El resultado se valida como patrón completo y se descarta si el
  clip cambia. Solo edita notas existentes; no hay todavía API de displays ni undo de
  proyecto. [Contrato y límites](LUA.md). Validación: compilación.

- Documento Loro headless para nombre, IDs, orden, grupos, instrumento, mute, solo, FX y MIDI de
  pistas. Reconcilia cambios sin recrear el orden CRDT, exporta/importa snapshots y
  actualizaciones, y guarda/carga archivos binarios con reemplazo atómico. Valida el
  esquema y la jerarquía al importar. Las cadenas FX conservan nodos, parámetros,
  bypass y contenedores anidados. Los clips MIDI guardan posición, recorte, propiedades
  y notas con IDs originales; se reconstruyen con el índice de carril actual.
  Tiempo y mezcla por pista se guardan como campos opcionales e independientes;
  dos copias pueden fusionar cambios en controles distintos. La metadata de clips
  WAV conserva ID, pista, ruta de origen y edición sin incluir muestras.
  Abrir/Guardar local prepara audio en worker y restaura Hay Piano, mezcla, Utility
  y la sesión Drums Latex.
  Atajos Ctrl+O/Ctrl+S/Ctrl+Shift+S y acciones `project.open/save/save_as`.
  Dirty y confirmación antes de abrir/cerrar; los estados aún no soportados se rechazan
  al guardar (Sampler/VST3/FX de host, MIDI Learn/Utility de salida modificados).
  Loro guarda los marcadores del Arrangement y los límites del loop. El zoom,
  el cursor y la activación del loop pertenecen a cada ventana.
  Pruebas: `ui::project::tests`.

- **Colectar audio:** `[+]` → **Colectar audio en carpeta…** o
  `:audio.collect '/ruta/carpeta-nueva'` copia las fuentes utilizadas a `Audio/`
  y escribe `session.loro` con rutas relativas. Una fuente compartida se copia
  una vez; si falta un archivo, la carpeta de destino no aparece. Los originales
  no se mueven. Aún no abre la sesión completa ni guarda estado de instrumentos.

- Piano roll: controles de la barra registrados en catálogo y comandos, formularios de
  parámetros musicales y transformaciones Lua (Q/H/Subdividir/Gate/Swing/Velocity/Random/Clamp).
  Selector real de clip, longitud no destructiva, canal MIDI 1–16, escala/tónica, duración,
  copy/cut/paste múltiple, Paint por arrastre, color picker, Follow y repetición por frames.
  Pointer (V) selecciona/mueve con clic; doble clic en vacío crea con duración de rejilla,
  y sobre una nota la elimina. Región selecciona, Delete/Backspace borra la selección,
  y Borrar región elimina al soltar (Esc cancela). Ctrl+A selecciona todas;
  Ctrl+Shift+A despeja. Acciones registradas y suavizado visual breve de mover/recortar
  y del ajuste final al grid, sin cambiar el resultado musical. Validado por compilación;
  pendiente valorar la sensación con ratón/touchpad en la app.
  Notas con borde de 0,7 px y sombra tenue. Empuje Lua al mover una nota o alargar su
  borde derecho: recorta vecinas del mismo tono, desde el lado del contacto; funciona
  al mover a izquierda/derecha. Mantiene un tick mínimo y detiene el avance al alcanzarlo.
  Retroceder restaura mientras dura el gesto; al soltar se confirma; Esc cancela todo.
  VM reutilizada por gesto, sin pasar controles ni ejecutar Lua durante paint/audio.
  Validación: compilación; interacción visual pendiente de probar en la app.
  Botones, teclado e iconos comparten operaciones. Las preferencias sobreviven cambios de
  clip durante la sesión; Edited compara con el estado al abrir. Velocity y los carriles CC/bend/presión editan datos reales; estos últimos tienen puntos
  independientes, scheduler, importación SMF, Loro y API Lua. Release velocity, probabilidad
  y pan por nota tienen carril, acción Lua y persistencia. Probabilidad se evalúa por vuelta;
  sfizz recibe release velocity y FluidSynth aplica pan por voz. Los otros backends
  conservan esas expresiones sin aplicar las que no soportan.
  También siguen pendientes undo y guardado completo de sesión. Inventario y validación:
  [PIANO_ROLL_ACTIONS.md](PIANO_ROLL_ACTIONS.md).

- Analizador RealFFT reutilizable para gráficas de efectos: el filtro del piano muestra
  un panel `<` `>` que alterna espectro de salida y visualizador de forma de onda.
  Espectro incluye guía de corte; la FFT corre en la UI con buffers
  preparados; el callback solo entrega muestras mediante una cola acotada.

- Piano reorganizado con la línea visual de Hay Sampler: cabecera/fuente compactas,
  bloques de perillas, bancos y créditos desplegables y teclado de 135 px. Arrastre/rueda,
  Shift para precisión, doble clic para reset y MIDI Learn conservado. Filtro estéreo real
  LP/HP/BP con corte logarítmico 20 Hz–20 kHz y resonancia Q 0,5–10, también en exportación.
  Descubrimiento de bancos y preparación del motor bajo demanda en un worker; sin cargar
  SoundFonts al arrancar. Stop/NoteOff cancelan solicitudes pendientes y un cambio de banco
  descarta preparaciones antiguas. Sin dependencias nuevas. Verificación completa con
  `scripts/check.sh`: formato, 104 tests y compilación; incluye filtro en exportación.
  Interacción visual/auditiva pendiente de sesión gráfica.

- Piano y Hay Sampler aparecen como fila de instrumento en Track FX. Insertarlos
  conserva Arrangement y abre el editor inferior; la vista central Instrument ya
  no forma parte de la navegación.

- Acción **Insertar sampler** en `[+]`, menú de pistas y `:sa`: crea una pista con
  una instancia nueva de Hay Sampler. Asignable a la barra.

- Hay Sampler basado en sfizz, accesible desde el [+] actual y `:sampler`. Panel compacto
  inspirado en Simpler con waveform, región/loop, Classic/1-Shot, nota raíz/afinación,
  polifonía, filtro LP12, ADSR y salida. Reutiliza botones, perillas y teclado de Hay.
  Carga por selector, drop externo o archivo seleccionado en biblioteca; prepara en background.
  Parámetros continuos por CC de alta resolución; cambios estructurales reemplazan el motor
  al terminar y cortan notas. Piano roll, controlador MIDI y exportación usan sfizz en la
  pista asignada. Scheduler y reproductor compartidos con el piano; no se añade otro reloj.
  Varias instancias en Arrangement, sin Warp/Slice/LFO/MPE ni persistencia.
  sfizz 1.2.3 compilado localmente; no se ejecutaron tests ni una sesión gráfica/auditiva.
  [Uso, arquitectura y construcción](SAMPLER.md).

- Track FX Tree junto al Arrangement, con el mismo TreeView extraído del explorador de archivos.
  [+] / A / :add conservan el catálogo general; FX añade un panel contextual, sin sustituir Add.
  Hay Utility se inserta en la pista/contenedor indicado. Serie/paralelo admiten anidamiento;
  selección, plegado y scroll por pista; bypass independiente, nombre, duplicar, quitar y drag/drop
  con rechazo de ciclos. Enter/doble clic: parámetros; B: bypass; F2: nombre; Ctrl+D: duplicar;
  Delete: quitar; A: Add; Espacio: transporte. Menú y formulario son los componentes existentes.
  `fx.show/add/serial/parallel/rename/parameters/duplicate/bypass/remove` están en catálogo/comandos.
  IDs estables; al duplicar nodos o pistas se generan identidades nuevas. Editar nombre/bypass
  no reconstruye filas; el árbol está cacheado y virtualizado. Su panel se puede reducir a cero.
  Utility procesa en audio/piano y exportación, mediante compilación lineal de serie/paralelo
  fuera del callback y publicación atómica suavizada. Un grupo compone su ganancia con sus hijos.
  Paralelo suma sin normalizar; vacío/bypass pasa la entrada. No añade EQ/Reverb ni efectos VST3,
  buses generales, mezcla multipista live, FX de Session ni persistencia/undo del proyecto.
  Validación: compilación; sin ejecutar tests ni validar interacción/audio en una sesión gráfica.

- Espacio inicia/detiene el transporte desde Arrangement, piano roll, explorador e instrumento,
  también en ventanas separadas y en modo Insert. Reutiliza Play/Stop existentes; Session conserva
  la audición del patrón. Mantener la tecla pulsada no alterna repetidamente. Campos de texto,
  comandos y diálogos conservan sus controles. Esc libera notas en el instrumento.
  Validación de este ajuste: compilación, sin ejecutar tests ni comprobación interactiva.

- GPUI Kit 0.9.0 integrado como biblioteca de UI, con runtime/plataformas 0.3.11 alineados.
  Primer uso: formulario de parámetros de acciones (exportar, importar por ruta, nombre/altura
  de pista y ganancia Utility). Campos de texto con selección, IME, copiar/cortar/pegar y
  undo/redo del campo; cantidades con botones y ↑/↓ según unidad/incremento del contrato;
  booleanos con casillas y botones OK/Cancelar de Kit. Tab/Shift+Tab recorren el diálogo,
  Enter desde un editor o Ctrl+Enter confirman, Esc cancela y devuelve el foco. Los errores
  conservan el borrador. El formulario aparece en la ventana que lo abrió, incluido el piano
  roll separado. Colores y contraste proceden del perfil Hay; el motor de audio no cambia.
  Este historial de texto no implementa undo/redo del proyecto. Validación: compilación,
  sin ejecutar tests ni comprobación interactiva de la UI.

- Explorador de bibliotecas en el borde izquierdo de Arrangement, Drums Latex y Mixer.
  El separador permite ajustar el ancho hasta ocultarlo. `e` en modo Normal abre
  y cierra el Explorador en la vista actual. Con el foco en el árbol, Esc también
  lo cierra. En el piano roll, Borrar queda disponible con Shift+E. Árbol con sangría y guías, carpetas primero, iconos
  audio/MIDI y selección con el contraste del perfil. Flechas/j/k/h/l navegan el árbol.
  «Añadir biblioteca» permite elegir carpetas; sus accesos sobreviven al reinicio en
  `~/.config/hay-daw/libraries` (o la carpeta de configuración del sistema). «Quitar» olvida
  el acceso sin borrar archivos. Bibliotecas desconectadas se conservan y muestran error.
  «Recargar» consulta cambios externos; todavía no hay vigilancia automática del disco.
  El botón ▶ preescucha archivos de audio con volumen independiente. **Auto** preescucha
  al seleccionar una muestra con las flechas o el ratón. Al cerrar el Explorador se detiene la audición.
  Doble clic/Enter insertan audio o MIDI en la pista activa y el cursor del Arrangement.
  `explorer.toggle`, `explorer.insert` y `file.import` están en catálogo e iconos; esta última
  recoge una ruta con el formulario declarativo. La importación conserva TrackId al reordenar.
  Modelo headless, entidad GPUI cacheada, lista virtual y E/S en background, incluido MIDI.
  Sin nuevas dependencias. Validación de este incremento: compilación, sin ejecutar tests.

- Grupos plegables con ▸/▾ en su cabecera y «Plegar/Desplegar grupo» en el menú contextual.
  Al plegar queda una única fila de grupo con su contador; sus hijos, clips y audio se conservan.
  Al entrar en un grupo, las pistas pasan a altura compacta (40 px), también al insertar
  una pista nueva dentro de él. Después se pueden ampliar manualmente; duplicar conserva
  la altura elegida en el original.
  Las cabeceras de los hijos tienen 12 px adicionales de sangría para marcar la jerarquía.
  Flechas/j/k y Shift+clic recorren únicamente las filas visibles. El menú de pistas ofrece
  altura Compacta (40 px), Predeterminada (perfil), Amplia (120 px) y Personalizada (32–240 px)
  para toda la selección. La personalizada reutiliza el formulario de acciones. Las filas
  compactas conservan nombre, mute, solo y + según la configuración de controles; las mayores
  recuperan el resto. Cabeceras, waveforms, MIDI, recorte y drag/drop comparten geometría variable.
  Comandos: `:track.fold`, `:track.height 40`, `:track.height.compact/default/tall`; también catálogo
  e iconos. Estado visual de sesión, sin alterar audio ni exportaciones; no se guarda al reiniciar.

- Selección con mayor contraste, separada del hover: cabeceras y carriles de todas las
  pistas seleccionadas, clips, filas de menús, buscador y selectores compartidos. En
  Configuración → Apariencia, «Contraste de selección» ofrece Suave/Medio/Alto y una vista
  comparativa. Se guarda automáticamente como `SELECTION_CONTRAST` en `~/.jaybu.profile`;
  por defecto `0.18`, rango `0.0–0.4`. Los fondos se adaptan al texto del tema para funcionar
  tanto en temas claros como oscuros; los temas existentes conservan la intensidad elegida,
  mientras que Ableton Live Dark aplica `0.22` de su preset.

- Pistas dinámicas: insertar, eliminar con sus clips, duplicar selección/clips, renombrar,
  color, mute/solo y grupos básicos de un nivel. Ctrl+clic selecciona varias cabeceras;
  Shift+clic selecciona un rango. El menú derecho usa las mismas filas planas y selector de
  color que los clips. En Arrangement, Delete o dos pulsaciones de `d` en modo Normal eliminan
  las pistas seleccionadas (incluidos hijos/clips de grupos); Esc u otra tecla cancela `d`.
  Arrastrar una cabecera separa visualmente la pista y sus clips del grid; flotan con el
  puntero mientras las demás filas muestran el nuevo orden y el hueco de destino.
  El orden musical se cambia al soltar. Las hijas se reordenan entre hermanas y los grupos
  se mueven con sus hijos.
  Mantener pulsada la tecla no dispara eliminaciones sucesivas. Los campos y overlays conservan
  su entrada de texto. Las acciones también se encuentran en el catálogo.
  Las acciones `track.insert/delete/duplicate/group/ungroup/rename/mute/solo`
  están en catálogo, comandos y selector de iconos. Renombrar usa el formulario de parámetros.
  Agrupar mueve las pistas juntas; desagrupar conserva los hijos. Eliminar un grupo elimina
  también sus hijos/clips; duplicarlo copia la estructura con IDs nuevos. La única instancia
  de piano conserva su asignación original: duplicar clips no crea un segundo instrumento.
  Un Arrangement sin pistas muestra fondo oscuro y un + central que abre el mismo buscador
  de `:add`/A. Desde allí se puede insertar una pista vacía o elegir el piano para crearla.
- Grupos como pistas contenedoras de audio/MIDI, sin clips ni grabación propios. El título
  muestra `[activas/total]` según mute. Mute/solo del grupo y nivel se heredan por los hijos;
  el balance suma el desplazamiento del grupo al de cada hijo y limita a L/R. También se
  aplica al snapshot de exportación; seleccionar un grupo exporta sus hijos (stems por hijo).
  Son controles jerárquicos básicos, no un bus de mezcla en vivo. `Track.chain` usa ahora el árbol FX recursivo descrito arriba.
  Los grupos de pistas siguen limitados a un nivel; no hay efectos VST3 de grupo ni bus DSP general. El proyecto sigue
  sin guardado/undo. En este incremento se valida únicamente compilación, sin ejecutar tests.

- Acciones con parámetros declarativos: texto, booleanos y cantidades con unidad/límites.
  «Exportar audio» desde catálogo o icono abre un formulario flotante con nombre/formato,
  carpeta, pistas, inicio/duración en beats, cola en segundos, frecuencia en Hz, mono y
  archivos individuales. Parte de los valores guardados; profundidad, calidad MP3 y Utility
  mantienen las preferencias. «Utility · ajustar ganancia» reutiliza el formulario en ×.
  Tab recorre los controles, ↑/↓ ajustan cantidades, Espacio alterna bool, Enter en un editor
  o Ctrl+Enter/OK ejecutan y Esc cancela. Los errores conservan el borrador; confirmar no
  modifica preferencias. Los comandos manuales mantienen su ejecución directa.

- Configuración organizada por categorías laterales: Apariencia, Pistas, Exportación y Atajos.
  Exportación permite guardar nombre/carpeta, varios formatos, master o archivos por pista,
  frecuencia, profundidad PCM, MP3 CBR/VBR, canales, Utility, pistas y rango/cola.
  El borrador se valida antes de guardar en `EXPORT_DEFAULTS` del perfil personal; reiniciar
  o `:reload` recupera los valores. «Exportar audio» y `:export` los usan; los argumentos
  explícitos del comando prevalecen. En el selector de iconos, ahora un botón SVG «+»,
  «Exportar audio» y «Configurar exportación» aparecen al principio.

- Regla de tiempo fija al pie del Arrangement, alineada con el grid: minutos/segundos,
  subdivisiones adaptadas al zoom y fracciones de segundo al acercarse. Comparte cursor,
  playhead, desplazamiento y zoom con la regla musical; clic coloca el cursor de edición.
  La conversión usa el BPM actual del Arrangement, editable desde el transporte o `:tempo`.
  El compás editable (`:meter`, por ejemplo `:meter 6/8`) gobierna las líneas y etiquetas
  de compás, la vista de piano y el redondeo de clips MIDI importados o capturados.
  Las posiciones internas siguen en negras a PPQ=960. Cambiar BPM detiene la audición
  activa para preparar los reproductores con el nuevo tempo; no hay mapa de tempo.
  El patrón de 16 pasos de Session conserva su duración independiente.

- Al arrastrar un archivo MIDI o audio sobre Arrangement se muestra una sombra con su nombre
  y una línea en el punto de inserción, usando el zoom y scroll actuales. Desaparece al salir,
  cancelar o soltar. Su ancho es una guía de un compás; la duración real se obtiene al importar.
  Mantiene la colocación libre existente y la importación de un archivo por gesto.

- **Exportación offline del Arrangement**: `:export -n 93.[mp3,wave] -master` o
  `-individuals`, también desde catálogo. WAV/AIFF/FLAC con libsndfile, MP3 CBR/VBR con LAME,
  conversión VHQ con libsoxr. Frecuencia, bits, mono, pistas, rango, cola, Utility y destino
  configurables por comando; progreso y `:export.cancel`. Snapshot independiente de cambios
  en UI, mezcla de clips superpuestos y stems alineados. Pruebas reales de codecs/MIDI sin
  dispositivo. [Opciones, dependencias y límites](EXPORT.md). Esta mezcla es offline;
  la audición en vivo aún usa reproductores excluyentes.

- **Hay Utility**: primer dispositivo interno de Elevate (`hay.utility`), construido por
  descriptor/fábrica como `Component → Volume → FunDSP`. Ganancia 0–2x, bypass suavizado,
  reset e inserción/retirada en un único slot de **salida de audición** mediante `:utility`.
  Buscar «Hay Utility» en Add inserta ahora una instancia en el Track FX Tree. `:utility.gain 0.5`, `:utility.bypass`,
  `:utility.reset` y `:utility.remove` comparten operaciones con el panel, transporte y MIDI.
  Los atajos `[`/`]` y `b` actúan ahora sobre este dispositivo; insertan el slot si está vacío.
  Audio, piano y percusión preparan su procesador antes de abrir el stream y reciben un snapshot
  atómico coherente. Utility se aplica después del nivel de pista y el paneo: bypass nunca
  cancela Mute/Solo. Retirar restablece sus valores y lleva suavemente a ganancia unitaria.
  Abrir :utility de nuevo reutiliza ese mismo slot de salida, independiente del árbol FX.
  La persistencia del proyecto sigue pendiente.

- **Materialize MIDI** (`:materialize`, `:clip.materialize`, menú contextual y buscador):
  clic selecciona un MIDI; Ctrl+clic añade/quita clips y sus marcos indican la selección.
  Con uno, consolida el recorte visible en un patrón nuevo; con varios de la misma pista,
  crea un único clip desde el primer inicio al último final, conservando silencios y notas
  solapadas. Sustituye solo los seleccionados después de preparar el resultado completo.
  Requiere clips desbloqueados con igual ganancia, mute, pitch y loop, que se conservan;
  nombre/color proceden del primero cronológico. El resultado queda sin recorte: es la nueva
  fuente MIDI, no un render de audio ni un guardado del proyecto.

- **Selección MIDI en Arrangement.** Ctrl+clic añade o quita clips. Arrastrar en
  un carril vacío selecciona por rectángulo y Ctrl+arrastre suma a la selección.
  Shift+clic en el cuerpo de un clip extiende la selección entre clips.
  Shift+arrastre conserva el desplazamiento del contenido. Arrastrar un clip
  seleccionado mueve el grupo con sus offsets y el snap del clip agarrado.
  Delete, Ctrl+C/X/V y Ctrl+D actúan sobre la selección. Pegar conserva las pistas
  y sitúa el primer clip en el cursor. Duplicar coloca el grupo tras su último borde.
  El menú permite silenciar, bloquear y colorear la selección. Ctrl+Z y Ctrl+Shift+Z
  deshacen o rehacen las operaciones MIDI registradas, incluido mover o recortar
  desde el puntero. La edición de pistas inicia un historial de clips nuevo.

- Arrangement: clips de audio/MIDI conservados en sus carriles, arrastre, recorte no destructivo
  desde ambos bordes, cursor, zoom y scroll. Los clips se pueden solapar sin borrarse; en pantalla
  el activo queda encima y MIDI se dibuja sobre audio. La reproducción simultánea aún no está disponible.
- La categoría **Acciones** del buscador incluye operaciones de clip: duplicar, dividir en cursor,
  restaurar recorte, mute, bloqueo, ganancia, movimiento entre pistas y eliminación. Renombrar y
  color abren sus opciones contextuales. El objetivo es el clip bajo el cursor de edición; en un
  solapamiento audio/MIDI, MIDI tiene prioridad visual y de selección.
  Las mismas opciones se invocan en modo Command (`:`) con `:clip.duplicate`, `:clip.split`,
  `:clip.delete`, `:clip.mute`, `:clip.lock`, `:clip.restore_trim`, `:clip.gain.down`,
  `:clip.gain.reset`, `:clip.gain.up`, `:clip.track.previous`, `:clip.track.next`,
  `:clip.rename`, `:clip.gain` y `:clip.color`; aparecen en la ayuda.
- Reproducción de archivo y piano SoundFont, cada uno con Volume/bypass.
- Touchpad en Arrangement y piano roll: pellizcar hace zoom horizontal anclado al
  puntero; dos dedos desplazan ambos ejes, incluidos movimientos diagonales y deltas
  fraccionales. En Arrangement desplaza tiempo/pistas; en el piano roll, tiempo/registro
  MIDI (0–127). Ctrl+rueda hace zoom y Shift+rueda desplaza horizontalmente.
  En el piano roll, Windows/Super + dos dedos hacia abajo aumenta la altura de las
  filas; Alt + dos dedos hacia arriba aumenta el ancho. El gesto contrario reduce
  cada dimensión. Ambas escalas son independientes, mantienen el punto musical bajo
  el puntero y no editan tono, duración ni posición de notas. La escala vertical
  permite desde mostrar las 128 notas MIDI hasta ampliar ocho veces la altura inicial.
  El piano roll permite volver al encuadre inicial con «Ajustar vista» o `0`, también
  en ventana separada. Los gestos solo cambian la vista, no clips, notas ni transporte.
  Se utiliza `PinchEvent` de la revisión actual de GPUI: el backend y el sistema deben
  entregar el gesto (Wayland con pointer-gestures, X11 con XInput 2.4). La dirección
  natural y la inercia recibida proceden del sistema; no se añade un reloj de gestos.
- Menú de clips MIDI/audio con el mismo estilo del menú de inserción: renombrar,
  duplicar a continuación, dividir en el cursor, restaurar recorte, silenciar,
  bloquear posición/tamaño, color, ganancia, mover de pista y eliminar. Solo MIDI
  ofrece «Editar en Piano Roll». Las opciones son texto plano, sin cajas ni sombras,
  con resaltado discreto al navegar. El color se elige en un selector visual al pie
  del menú (siete muestras y «A» para heredar el de la pista), compartido con las pistas.
  Izquierda/derecha recorren sus muestras y Enter aplica. Ganancia tiene página secundaria.
  Flechas y Enter navegan/ejecutan; Escape vuelve o cierra. Al renombrar, escribir
  sustituye el nombre seleccionado; Ctrl+A selecciona todo, Enter guarda y Escape cancela.
  Clic derecho sobre un clip conserva el cursor de edición para dividir en él;
  las dos partes deben medir al menos 0,25 beats. El bloqueo impide dividir,
  restaurar, mover y redimensionar. Restaurar conserva la alineación temporal
  sin extender antes del beat cero. WAV conserva su nombre de archivo original.
  Loop y transposición no se ofrecen en el menú mientras su reproducción siga pendiente.
- Efecto de partículas del playhead aislado en UI, con particula-rs y fastrand.
- **Drums Latex** (`2` / `:pattern`) muestra Canción y el editor de batería junto a
  Arrangement. La matriz organiza ocurrencias por compás. Clic en una pieza reemplaza
  los pasos con el Piano Roll Light para editar tono, duración y velocidad.
  **+ Patrón** crea un compás vacío con el compás y la subdivisión del patrón activo.
  La rejilla distingue compases, pulsos y pasos. Clic derecho sobre un golpe lo divide
  dentro de su celda. Repite para programar rolls de hasta ocho golpes y usa la rueda
  sobre el pad para ajustar su velocidad. El secuenciador arranca sin piezas.
  Suelta audio del Explorador en el espacio vacío para crear una fila. Suéltalo
  sobre una fila para cambiar su primera capa y conservar sus notas y ajustes.
  **+ Muestra** también crea una fila. **Ajustes** permite elegir qué capa cambiar.
  El proyecto guarda el kit, los patrones y sus ajustes de rejilla.
- **Audio de Drums Latex:** Patrón y Canción publican sus notas durante Play y usan el
  transporte compartido. Una pieza con muestras usa sfizz y sus capas por velocidad.
  Las muestras nuevas arrancan con **Cola completa** y **Cortar al repetir**.
  En **Ajustes**, cada pieza tiene su envolvente de amplitud y puede dejar que sus
  golpes se superpongan. La perilla **Offset** salta un porcentaje del inicio de cada
  muestra. El ajuste se guarda por capa. En Arrangement el fin automático espera las
  colas one-shot.
  Los kits anteriores conservan sus voces sintetizadas. Los picos de pieza y bus
  se miden después de sus faders.
- **Mixers reales:** la mesa del proyecto y el panel Mixer de Drums Latex comparten
  tiras con mute, solo, paneo y fader vertical con lectura en dB. Los medidores
  leen picos publicados por el transporte común. Master usa la ganancia y el
  bypass de Utility. El bus Drums y cada pieza conservan su mezcla en el proyecto.
- Biblioteca musical sin GPUI/CPAL: patrón variable, notas simultáneas, tempo constante,
  transporte en frames y plan NoteOn/NoteOff con offsets por buffer.
- Buscador tipo rofi con `[+]`, `a` o `:add`: filtra instrumentos, primitivos, componentes
  y acciones sin distinguir acentos. Navegación con ↑/↓, Enter y Escape.
- Selector de iconos con todas las acciones ejecutables del catálogo (incluido Materialize,
  edición de clips y vistas), más controles de transporte, pistas, instrumento y zoom.
  El Piano Roll ofrece sus controles visuales, ajuste de vista y zoom por eje; las herramientas
  de edición pendientes conservan la etiqueta «mock». Iconos y acciones tienen búsquedas
  independientes (Tab alterna, Enter asigna) y listas desplazables. Las acciones nuevas del
  catálogo aparecen automáticamente en Transporte; las asignaciones duran la sesión.
- El `[+]` asigna el piano a su pista y la cabecera muestra `Upright Piano KW`; Track FX
  muestra el instrumento de la pista activa. `a`/`:add` usan la pista seleccionada.
- Piano desacoplado de la vista: `src/instruments/piano.rs` posee reproductor, notas
  sostenidas y ratón; la vista pinta el descriptor de `elevate::catalog`.
- Demo offline `sequencer` y contratos de fronteras, IDs, errores e invariancia por tamaño de buffer.

- Piano separable en ventana propia del sistema (botón o `:detach` / `:dock`): sigue
  sonando al cambiar de vista; teclado y ratón funcionan en esa ventana.

- Teclado del ordenador como controlador MIDI reutilizable (`M` / botón / `:midi`):
  octava Z/X, velocity C/V, desactivado por defecto; indicador en la barra de estado.

- Parámetros del piano (RustySynth): Master, Volume/Expression/Pan/Modulación, sends de
  Reverb y Chorus, Sustain, Pitch bend, rango de bend, afinación fina/gruesa (RPN) y, al
  abrir el piano, Polifonía y Reverb+chorus. Click en la etiqueta restaura el valor por defecto.
- Selector de bancos SoundFont (`.sf2`) y presets (Bank/Program MIDI) dentro del editor
  de instrumento: descubre automáticamente `assets/soundfonts/` y `assets/soundfonts/freepats/`,
  muestra el nombre oficial y los créditos/licencia del autor leídos de cada `.readme.txt`.
- Componente `MidiClip` y grabación/recuperación MIDI (`MidiCapture`): mapea todo lo tocado
  (por controlador o teclado gráfico) a `NoteEvent` en ticks (`Pattern`), permite **Recuperar MIDI**
  retrospectivamente o **Grabar MIDI** (`●` / `:record` / `:capture`), inserta el clip en el carril
  del Arrangement y lo reproduce de forma sample-accurate a través del instrumento SoundFont.
- Track Headers configurables estilo REAPER TCP (`TrackHeaderConfig` en `src/ui/views/tracks.rs`)
  con perillas rotatorias en GPU (`src/ui/components/knob.rs`): Pan bipolar y Volumen unipolar en
  forma de perilla (`knobs`, activo por defecto) o barras (`bars`), arrastre vertical o rueda para ajustar y
  clic derecho para restaurar al centro/defecto; tamaño por defecto 28 px y arrastre vertical
  continuo, además de presets (`standard`, `compact`, `mixer`,
  `minimal`) y conmutadores de elementos en `◈ Hay` o `~/.jaybu.profile` (`TRACK_CONTROL_STYLE`,
  `TRACK_HEADER_LAYOUT`, `TRACK_HEADER_HIDE`, `KNOB_SIZE`). La cabecera agrupa visualmente
  identidad, mezcla, estado e instrumentos/FX; la configuración organiza los elementos con
  las mismas asociaciones. El color de pista se concentra en la franja lateral y los controles
  inactivos tienen menos contraste. Los bordes exteriores usan un valor neutro más firme y
  los espacios entre paneles y filas usan una superficie más oscura derivada del tema.
- Los controles M/S/R de los headers son operativos: M silencia, S deja audible solo la pista
  seleccionada (combinable con M) y R inicia/detiene la captura MIDI dirigida a esa pista.
  El contrato de audibilidad vive en `musical::track`; el stream existente recibe la ganancia
  mediante su adaptador, sin procesamiento ni GPUI en el callback.
- Pan y volumen de pista responden a rueda y click; el paneo se aplica en el adaptador estéreo
  (`audio::stereo_pan`) después de Volume, leyendo un valor atómico por bloque y sin asignar.
- Al abrir un clip MIDI, Arrangement queda arriba y el piano roll acoplado debajo. Separarlo
  en una ventana muestra el Mixer del proyecto en el panel inferior; cerrar la ventana lo vuelve a acoplar.
- Puntero inmersivo en GPU (`src/ui/cursor_fx.rs` con `particula-rs` + `fastrand`): cinco modos
  seleccionables desde Configuración (`◈ Hay`), comandos (`:cursor fire|sparks|neon|stars|off`)
  o `~/.jaybu.profile` (`CURSOR_FX=fire`), incluyendo el efecto **Fueguito** por defecto.
- Tema y efecto del cursor se guardan automáticamente al seleccionarlos, también por comando.
  Configuración concentra estos controles; ya no están en la barra superior ni en las acciones
  asignables al Transporte. El perfil conserva dimensiones, claves ajenas y comentarios;
  se actualizan también los colores para que una paleta explícita antigua no anule el tema
  al reiniciar o recargar. Los errores de guardado se muestran en Configuración y en el estado.

## Limitaciones actuales

- Polifonía, Reverb+chorus y el cambio de archivo `.sf2` solo los lee RustySynth al crearse:
  cambiarlos con el piano abierto lo cierra (corta notas) y se reabre en el siguiente note-on.
  Cambiar de preset dentro del mismo banco sí se aplica en vivo por MIDI Bank/Program.
- La audición live individual fuera de Play todavía usa adaptadores separados por instrumento.
- No hay tempo map (cambios de BPM/compás en el tiempo) ni chase de notas sostenidas al hacer seek en mitad de una nota.
- El Freeze de pistas es de sesión (en memoria + WAV temporal): al cerrar y reabrir el `.loro` la pista vuelve descongelada.
- Las ramas de Hilo con VST3 siguen rechazándose explícitamente en exportación offline hasta ampliar ese render.

## Todavía pendiente

- **Freeze persistente en proyecto**: guardar la referencia del audio congelado (o re-congelar bajo demanda) dentro del proyecto `.loro`.
- **Tempo map y chase de notas sostenidas** al saltar el playhead dentro de un acorde o nota larga.
- **Exportación offline de ramas Hilo con VST3** y soporte CLAP.
- **Docking libre** (paneles acoplables arbitrarios con memoria de posición) y **Flatpak actualizado** (`cargo-sources.json` sincronizado con `Cargo.lock`).

## Próximos incrementos recomendados

1. **Freeze persistente en `.loro`**.
2. **Tempo map y chase de notas sostenidas**.
3. **Exportación offline de ramas Hilo con VST3** y actualización del manifiesto Flatpak.

La futura arquitectura completa se mantiene como dirección; estos puntos son tareas
concretas, no módulos vacíos ya creados.

## Partículas: tokens opcionales

Añadir a `~/.jaybu.profile` y recargar con `R` o `:reload`:

```ini
PLAYHEAD_PARTICLE_RATE=120
PLAYHEAD_PARTICLE_LIFE=0.6
PLAYHEAD_PARTICLE_SIZE=2
PLAYHEAD_PARTICLE_SPEED=70
PLAYHEAD_PARTICLE_GRAVITY=60
PLAYHEAD_PARTICLE_COLOR=52c77a
CURSOR_FX=fire
TRACK_CONTROL_STYLE=knobs
KNOB_SIZE=28
TRACK_HEADER_LAYOUT=standard
# Ejemplo TCP a medida por filas: TRACK_HEADER_LAYOUT=name,mute,solo,add|vol,pct,pan
# Ejemplo ocultar elementos: TRACK_HEADER_HIDE=pan,pct
```

Rate en partículas/segundo; vida en segundos; tamaño/velocidad/gravedad en píxeles,
píxeles/segundo y píxeles/segundo². Rate 0 desactiva emisión. Pool máximo: 512.
Solo emite al avanzar el playhead visible; al detenerse la estela se desvanece.
Su reloj visual está separado del transporte musical.

La acción **Afinar pista · StompTuner** (`track.tuner`) activa una lectura de nota, Hz y cents en la barra superior con la señal de la pista del cursor después de sus FX. El mismo botón cierra la lectura y retira el monitor. El monitor es local y temporal. Al cortar un WAV durante Play, el editor sigue al nuevo fragmento y las dos mitades contiguas conservan la curva de cruce original.

Track FX abre en Ruta. Se recorre cada cadena en serie o por ramas paralelas, con su entrada y salida. Cada rama paralela tiene nivel propio y Solo. Los solos activos se suman dentro de ese paralelo; Play y Exportar usan la misma mezcla. Doble clic en el fader restaura 0 dB. Árbol permite reordenar los nodos por arrastre.

**Hey Convolver** se inserta desde Track FX o con `:fx.convolver`. Los tres gabinetes de fábrica son modelos sintéticos. El panel usa una veta de madera teñida con la paleta activa. En el dibujo del altavoz puedes elegir el centro, el cono o el borde. El borde suaviza los agudos. Una captura importada conserva la posición de micrófono del WAV. La zona de carga acepta una IR WAV de hasta un segundo desde el Explorer y guarda su PCM estéreo dentro del proyecto. Cada rama y cada render offline preparan su propia historia de convolución.
