//! Command index for the minibuffer; rendering and execution share the same state.
use super::DawApp;
use elevate::catalog::{self, CatalogAction};

type Suggestion = (String, String);

/// Aliases and commands with predefined values that do not appear as standalone entries.
const KNOWN: &[(&str, &str)] = &[
    ("list device", "List available audio interfaces"),
    ("use device", "Choose audio interface"),
    ("add", "Open catalog browser"),
    ("arr", "Arrangement view"),
    ("arrangement", "Arrangement view"),
    (
        "audio.stems",
        "Separate audio into drums, bass, other and vocals with Hay Chop MIDI",
    ),
    ("audio.to_midi", "Transcribe audio clip to polyphonic MIDI"),
    ("auto", "Toggle Automation mode (Ctrl+Shift+A)"),
    ("auto.clear", "Clear automation on selected track"),
    ("auto.next", "Switch to next automation parameter on track"),
    ("auto.pan", "Automation: show Pan curve"),
    ("auto.vol", "Automation: show Volume curve"),
    ("auto.vst", "Automate the last touched parameter on a VST3"),
    ("lfo", "Open Hay LFO visual panel (Ableton-style)"),
    ("lfo.open", "Open Hay LFO visual panel in Track FX"),
    (
        "lfo.add",
        "Create LFO and map it to track (e.g. lfo.add pan 1/4 0.6 sine)",
    ),
    (
        "lfo.rate",
        "Change LFO rate (e.g. lfo.rate 1/8 or lfo.rate 2hz)",
    ),
    (
        "lfo.shape",
        "Change LFO waveform (sine/tri/saw/saw_down/square/sh)",
    ),
    (
        "lfo.depth",
        "Change LFO route depth (-100..100 or -1.0..1.0)",
    ),
    ("lfo.polarity", "Change LFO polarity (bipolar / unipolar)"),
    ("lfo.remove", "Remove LFO by ID or clear track routes"),
    ("lfo.list", "Show active LFO routes in project"),
    ("env", "Open Hay Env Follower visual panel (Ableton-style)"),
    ("env.open", "Open Hay Env Follower panel in Track FX"),
    (
        "env.add",
        "Create Envelope Follower and map it to track (e.g. env.add vol | pan)",
    ),
    ("keymap jap", "Shortcuts: Jap Studio preset (default)"),
    (
        "keymap ableton",
        "Shortcuts: Ableton Live preset (Tab, Ctrl+E split, A, Ctrl+F)",
    ),
    (
        "keymap fl",
        "Shortcuts: FL Studio preset (F5–F9, Ctrl+B, Ctrl+R)",
    ),
    ("lang es", "Idioma: Español"),
    ("lang en", "Language: English"),
    ("lang pt", "Idioma: Português"),
    ("lang fr", "Langue: Français"),
    ("lang ja", "言語: 日本語"),
    ("lang zh", "语言 · 简体中文"),
    ("browse", "Open browser"),
    ("capture", "Capture played MIDI"),
    ("click", "Toggle metronome (Ctrl+K)"),
    ("consolidate", "Consolidate selected clips (Ctrl+J)"),
    ("countin", "Cycle recording count-in (0/1/2 bars)"),
    ("metro", "Toggle metronome (Ctrl+K)"),
    ("metro.vol", "Adjust metronome volume (0–150%)"),
    ("cursor fire", "Cursor effect: fire"),
    ("cursor neon", "Cursor effect: neon"),
    ("cursor off", "No cursor effect"),
    ("cursor sparks", "Cursor effect: sparks"),
    ("cursor stars", "Cursor effect: stars"),
    ("detach", "Detach instrument into window"),
    ("dock", "Dock instrument window"),
    ("export", "Export Arrangement audio"),
    ("export.cancel", "Cancel ongoing export"),
    ("export.help", "Show export help"),
    ("export.midi", "Export Arrangement MIDI tracks to .mid"),
    ("export.settings", "Open export preferences"),
    ("explorer", "Show/hide explorer"),
    ("explorer.insert", "Insert explorer selection"),
    ("explorer.toggle", "Show/hide explorer"),
    ("file.import", "Import audio or MIDI file"),
    ("freeze", "Freeze or unfreeze selected track (save CPU)"),
    ("unfreeze", "Unfreeze selected track"),
    (
        "learn.vst",
        "MIDI Learn the last touched parameter on a VST3",
    ),
    ("fx.match", "Match the selected effect by LUFS-S or RMS"),
    ("fx.match.reset", "Clear the selected device’s output trim"),
    ("fx.components.reload", "Reload Lua audio components"),
    ("fx.parameter", "Change a control on the selected FX by ID"),
    ("lilypond.import", "Import LilyPond (.ly) as piano tracks"),
    ("hydrogen.import", "Import Hydrogen song or kit"),
    ("drum.swing", "Adjust Drums pattern swing (0–75%)"),
    ("kit.load", "Load a saved drum kit (.haykit)"),
    ("kit.save", "Save the current drum kit (.haykit)"),
    ("icons", "Toolbar icon picker"),
    ("guitar", "Play Hay Guitar · physical acoustic guitar"),
    ("choir", "Play Hay Choir · vocal ensemble"),
    ("inst", "Open instrument editor"),
    ("instrument", "Open instrument editor"),
    ("kbd", "Toggle MIDI keyboard"),
    ("learn", "Enable MIDI Learn"),
    ("learn.list", "Open MIDI Learn mappings manager"),
    ("midi.map", "Open MIDI Learn mappings manager"),
    ("materialize", "Materialize MIDI selection"),
    ("master.fx", "Open Master Bus FX chain (M-FX)"),
    ("mfx", "Open Master Bus FX chain (M-FX)"),
    ("meter", "Change time signature"),
    ("midi", "Toggle MIDI keyboard"),
    ("midi.gate", "Apply duration (Gate) to selection"),
    ("midi.scale.clamp", "Clamp selection to C minor"),
    ("midi.swing", "Apply swing to selection"),
    ("midi-scan", "Scan for hardware MIDI controllers"),
    ("mix", "Mixer view"),
    ("mixer", "Mixer view"),
    (
        "paint.sample",
        "Paint selected sample anywhere on Arrangement (Snap grid or Free)",
    ),
    ("pat", "Pattern view"),
    ("pattern", "Pattern view"),
    ("piano", "Open piano editor"),
    ("transport.seek", "Seek to a position in beats"),
    ("transport.loop", "Audio loop: start end / off"),
    ("play", "Start playback"),
    ("rec", "Toggle MIDI recording"),
    (
        "rec.audio",
        "Record audio from microphone/interface onto track",
    ),
    ("rec.stereo", "Toggle Mono / Stereo audio recording"),
    ("record", "Toggle MIDI recording"),
    ("reload", "Reload theme and profile"),
    ("return", "Insert Return (FX) bus for auxiliary sends"),
    ("sa", "Insert Hay Sampler track"),
    (
        "chop",
        "New Hay Chop track · slice a sample across MIDI notes",
    ),
    ("sampler", "Open Hay Sampler"),
    ("session", "Session view"),
    ("stop", "Stop playback"),
    ("hilo.layer", "Selected Thread in layers"),
    ("hilo.rr", "Selected Thread in round robin"),
    (
        "tejer.selection",
        "Alternate notes across selected instruments",
    ),
    ("hilo.off", "Disable selected Thread"),
    (
        "track.template.hilo",
        "Group two existing instruments in Round-Robin Thread",
    ),
    ("tap", "Tap Tempo · tap the beat to calculate BPM"),
    ("tempo", "Change tempo"),
    ("theme", "Change theme (daylight / nightly)"),
    ("theme daylight", "Daylight Studio"),
    ("theme nightly", "Nightly Studio"),
    ("toolbar", "Toolbar icon picker"),
    ("track.delete", "Delete selected track"),
    ("track.duplicate", "Duplicate selected track"),
    ("track.fold", "Fold/unfold group"),
    ("track.group", "Group selected tracks"),
    ("track.height.compact", "Compact height (40 px)"),
    ("track.height.default", "Default height"),
    ("track.height.tall", "Tall height (120 px)"),
    ("track.insert", "Insert new track"),
    ("track.insert_return", "Insert Return (FX) bus"),
    ("track.insert_sampler", "Insert Hay Sampler track"),
    ("track.midi", "Toggle track MIDI"),
    ("track.mute", "Mute/unmute track"),
    ("track.rename", "Rename track"),
    ("track.solo", "Solo track"),
    ("track.ungroup", "Ungroup tracks"),
    ("time.insert", "Insert empty bars before cursor (Ctrl+I)"),
    (
        "insert.silence",
        "Prompt for bars to insert before cursor (Ctrl+I)",
    ),
    ("time.insert", "Insert empty bars before cursor (Ctrl+I)"),
    (
        "insert.silence",
        "Prompt for bars to insert before cursor (Ctrl+I)",
    ),
    ("utility", "Open Hay Utility"),
    ("utility.bypass", "Toggle Utility bypass"),
    ("utility.remove", "Remove Hay Utility"),
    ("utility.reset", "Reset Utility gain"),
    #[cfg(target_os = "linux")]
    (
        "wine-install",
        "Launch a Windows .exe/.msi VST installer in a Wine prefix",
    ),
];

pub(super) fn completions(
    query: &str,
    tools: &[catalog::tools::ToolCatalogEntry],
) -> Vec<Suggestion> {
    let query = query.trim_start().to_ascii_lowercase();
    let mut results: Vec<Suggestion> = KNOWN
        .iter()
        .map(|(command, description)| (command.to_string(), description.to_string()))
        .collect();
    for entry in catalog::entries() {
        if let CatalogAction::Invoke(command) = entry.action {
            if !results.iter().any(|(known, _)| *known == command) {
                results.push((command.into(), entry.name.into()));
            }
        }
    }
    for tool in tools {
        if let CatalogAction::Invoke(command) = &tool.entry.action {
            results.push((command.clone(), tool.entry.name.clone()));
        }
    }
    results.retain(|(command, description)| {
        query.is_empty()
            || command.to_ascii_lowercase().contains(&query)
            || description.to_ascii_lowercase().contains(&query)
    });
    results.sort_by(|a, b| {
        let rank = |command: &str| {
            if command == query {
                0
            } else if command.starts_with(&query) {
                1
            } else {
                2
            }
        };
        rank(&a.0).cmp(&rank(&b.0)).then_with(|| a.0.cmp(&b.0))
    });
    results
}

impl DawApp {
    pub(super) fn cmd_completions(&self) -> Vec<Suggestion> {
        completions(&self.command_buffer, self.palette.tool_entries())
    }

    pub(super) fn move_command_selection(&mut self, backwards: bool) {
        let count = self.cmd_completions().len();
        if count == 0 {
            self.cmd_selected = None;
            return;
        }
        self.cmd_selected = Some(match self.cmd_selected {
            None if backwards => count - 1,
            None => 0,
            Some(0) if backwards => count - 1,
            Some(index) if backwards => index - 1,
            Some(index) => (index + 1) % count,
        });
    }

    pub(super) fn complete_command(&mut self) {
        if let Some((command, _)) = self.cmd_completions().get(self.cmd_selected.unwrap_or(0)) {
            self.command_buffer = (*command).to_string();
            self.cmd_selected = None;
        }
    }
}
