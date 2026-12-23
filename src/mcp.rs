//! MCP server (Model Context Protocol, JSON-RPC 2.0 over stdio) and local Unix IPC bridge.
//! No network ports or external dependencies: connects AI clients to the running DAW instance.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
#[cfg(not(unix))]
use std::net::{TcpListener, TcpStream};
#[cfg(unix)]
use std::os::unix::{
    fs::PermissionsExt,
    net::{UnixListener, UnixStream},
};
use std::{
    io::{self, BufRead, BufReader, Write},
    path::{Path, PathBuf},
    sync::mpsc,
    thread,
    time::Duration,
};

const PROTOCOL_VERSION: &str = "2024-11-05";
const SERVER_NAME: &str = "jap-studio";
const SERVER_VERSION: &str = "0.8.0";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct IpcRequest {
    pub tool: String,
    #[serde(default)]
    pub arguments: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct IpcResponse {
    pub ok: bool,
    pub result: Value,
}

pub(crate) struct IncomingMcpCall {
    pub request: IpcRequest,
    pub reply: mpsc::SyncSender<IpcResponse>,
}

/// IPC bridge on the running DAW side: listens on a local Unix socket and forwards
/// each call to the application thread without blocking the UI.
pub(crate) struct McpHost {
    socket_path: PathBuf,
}

impl Drop for McpHost {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.socket_path);
    }
}

pub(crate) fn socket_path() -> PathBuf {
    if let Ok(custom) = std::env::var("HAY_MCP_SOCKET")
        && !custom.trim().is_empty()
    {
        return PathBuf::from(custom);
    }
    if let Ok(runtime) = std::env::var("XDG_RUNTIME_DIR")
        && !runtime.trim().is_empty()
    {
        return PathBuf::from(runtime).join("hay-daw-mcp.sock");
    }
    std::env::temp_dir().join("hay-daw-mcp.sock")
}

impl McpHost {
    pub fn start() -> Result<(Self, mpsc::Receiver<IncomingMcpCall>), String> {
        Self::start_at(socket_path())
    }

    pub fn start_at(path: PathBuf) -> Result<(Self, mpsc::Receiver<IncomingMcpCall>), String> {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::remove_file(&path);
        #[cfg(unix)]
        let listener = {
            let listener = UnixListener::bind(&path)
                .map_err(|e| format!("Could not open MCP socket {}: {e}", path.display()))?;
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
            listener
        };
        #[cfg(not(unix))]
        let listener = {
            let listener = TcpListener::bind("127.0.0.1:0")
                .map_err(|e| format!("Could not open local MCP port: {e}"))?;
            let addr = listener.local_addr().map_err(|e| e.to_string())?;
            std::fs::write(&path, addr.to_string())
                .map_err(|e| format!("Could not write {}: {e}", path.display()))?;
            listener
        };
        let (tx, rx) = mpsc::channel::<IncomingMcpCall>();
        thread::Builder::new()
            .name("mcp-ipc-host".into())
            .spawn(move || {
                for incoming in listener.incoming() {
                    let Ok(stream) = incoming else {
                        continue;
                    };
                    let tx = tx.clone();
                    thread::spawn(move || handle_ipc_client(stream, tx));
                }
            })
            .map_err(|e| format!("MCP IPC thread: {e}"))?;
        Ok((Self { socket_path: path }, rx))
    }
}

#[cfg(unix)]
type IpcStream = UnixStream;
#[cfg(not(unix))]
type IpcStream = TcpStream;

fn handle_ipc_client(mut stream: IpcStream, tx: mpsc::Sender<IncomingMcpCall>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(20)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let Ok(reader_stream) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(reader_stream);
    let mut line = String::new();
    while let Ok(bytes) = reader.read_line(&mut line) {
        if bytes == 0 {
            break;
        }
        let response = match serde_json::from_str::<IpcRequest>(line.trim()) {
            Ok(request) => {
                let (reply_tx, reply_rx) = mpsc::sync_channel(1);
                if tx
                    .send(IncomingMcpCall {
                        request,
                        reply: reply_tx,
                    })
                    .is_err()
                {
                    IpcResponse {
                        ok: false,
                        result: json!("Jap Studio closed"),
                    }
                } else {
                    reply_rx
                        .recv_timeout(Duration::from_secs(8))
                        .unwrap_or_else(|_| IpcResponse {
                            ok: false,
                            result: json!("Timed out waiting for the DAW"),
                        })
                }
            }
            Err(error) => IpcResponse {
                ok: false,
                result: json!(format!("Invalid IPC request: {error}")),
            },
        };
        if let Ok(encoded) = serde_json::to_string(&response) {
            if writeln!(stream, "{encoded}").is_err() || stream.flush().is_err() {
                break;
            }
        }
        line.clear();
    }
}

fn call_daw(path: &Path, request: &IpcRequest) -> Result<IpcResponse, String> {
    #[cfg(unix)]
    let mut stream = UnixStream::connect(path).map_err(|_| {
        format!(
            "Jap Studio is not running (socket {} not found). Launch hay-daw first.",
            path.display()
        )
    })?;
    #[cfg(not(unix))]
    let mut stream = {
        let addr = std::fs::read_to_string(path).map_err(|_| {
            format!(
                "Jap Studio is not running ({} not found). Launch jap-studio.exe first.",
                path.display()
            )
        })?;
        TcpStream::connect(addr.trim())
            .map_err(|e| format!("Could not connect to Jap Studio ({}): {e}", addr.trim()))?
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(20)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let encoded = serde_json::to_string(request).map_err(|e| e.to_string())?;
    writeln!(stream, "{encoded}").map_err(|e| e.to_string())?;
    stream.flush().map_err(|e| e.to_string())?;
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    let n = reader.read_line(&mut line).map_err(|e| e.to_string())?;
    if n == 0 {
        return Err("Jap Studio closed the connection without replying".into());
    }
    serde_json::from_str::<IpcResponse>(line.trim())
        .map_err(|e| format!("Invalid response from Jap Studio: {e}"))
}

/// Runs the standard MCP server over stdin/stdout (invoked with `hay-daw --mcp`).
pub(crate) fn run_stdio_server() -> Result<(), String> {
    let sock = socket_path();
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    for line in stdin.lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(reply) = handle_jsonrpc_message(trimmed, &sock) {
            let encoded = serde_json::to_string(&reply).map_err(|e| e.to_string())?;
            writeln!(out, "{encoded}").map_err(|e| e.to_string())?;
            out.flush().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

pub(crate) fn handle_jsonrpc_message(raw: &str, sock: &Path) -> Option<Value> {
    let msg: Value = match serde_json::from_str(raw) {
        Ok(v) => v,
        Err(err) => {
            return Some(json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": { "code": -32700, "message": format!("Parse error: {err}") }
            }));
        }
    };
    let id = msg.get("id").cloned();
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let params = msg.get("params").cloned().unwrap_or(Value::Null);

    // JSON-RPC notifications (without `id`) do not receive a response.
    if id.is_none() || method.starts_with("notifications/") {
        return None;
    }
    let id = id.unwrap();

    match method {
        "initialize" => Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": {
                    "tools": {}
                },
                "serverInfo": {
                    "name": SERVER_NAME,
                    "version": SERVER_VERSION
                }
            }
        })),
        "ping" => Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {}
        })),
        "tools/list" => Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "tools": tool_definitions()
            }
        })),
        "tools/call" => {
            let name = params
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let arguments = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let req = IpcRequest {
                tool: name,
                arguments,
            };
            match call_daw(sock, &req) {
                Ok(resp) => {
                    let text = if let Some(s) = resp.result.as_str() {
                        s.to_owned()
                    } else {
                        serde_json::to_string_pretty(&resp.result).unwrap_or_default()
                    };
                    Some(json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": [{ "type": "text", "text": text }],
                            "isError": !resp.ok
                        }
                    }))
                }
                Err(error) => Some(json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "content": [{ "type": "text", "text": error }],
                        "isError": true
                    }
                })),
            }
        }
        other => Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32601, "message": format!("Method not found: {other}") }
        })),
    }
}

fn tool_definitions() -> Value {
    json!([
        {
            "name": "get_project_state",
            "description": "Returns the full state of the open project in Jap Studio: tempo, time signature, playback, tracks (level, pan, mute, solo, instrument, FX), Master FX, and the Drums/MPC sequencer.",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        },
        {
            "name": "set_transport",
            "description": "Controls DAW transport: play, stop, change BPM live, or enable/disable the metronome.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["play", "stop", "toggle"] },
                    "tempo_bpm": { "type": "number", "minimum": 20, "maximum": 300 },
                    "metronome": { "type": "boolean" }
                }
            }
        },
        {
            "name": "add_track",
            "description": "Creates a new track in the Arrangement and optionally assigns a native instrument (piano, choppin, sampler, chop, or synth).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "instrument": { "type": "string", "enum": ["none", "piano", "choppin", "coopiano", "sampler", "chop", "synth"] }
                }
            }
        },
        {
            "name": "set_track_mix",
            "description": "Adjusts volume (0–100, 75 = 0 dB), pan (0–100, 50 = center), mute, solo, or name of a track by index.",
            "inputSchema": {
                "type": "object",
                "required": ["track_index"],
                "properties": {
                    "track_index": { "type": "integer", "minimum": 0 },
                    "level": { "type": "integer", "minimum": 0, "maximum": 100 },
                    "pan": { "type": "integer", "minimum": 0, "maximum": 100 },
                    "mute": { "type": "boolean" },
                    "solo": { "type": "boolean" },
                    "name": { "type": "string" }
                }
            }
        },
        {
            "name": "add_fx",
            "description": "Inserts a native Hey effect on a track (track_index) or on the Master bus (if track_index is omitted). Accepts short aliases: eq, compressor, limiter, echo, reverb, filter, volume, convolver, or an exact hay.fx.* ID",
            "inputSchema": {
                "type": "object",
                "required": ["fx_id"],
                "properties": {
                    "track_index": { "type": "integer", "minimum": 0 },
                    "fx_id": { "type": "string" }
                }
            }
        },
        {
            "name": "write_midi_clip",
            "description": "Creates and inserts a MIDI clip with chords or melody onto a track in the Arrangement.",
            "inputSchema": {
                "type": "object",
                "required": ["track_index", "notes"],
                "properties": {
                    "track_index": { "type": "integer", "minimum": 0 },
                    "start_beat": { "type": "number", "default": 0 },
                    "length_beats": { "type": "number", "minimum": 0.25 },
                    "name": { "type": "string" },
                    "notes": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "required": ["pitch", "start_beat", "duration_beats"],
                            "properties": {
                                "pitch": { "type": "integer", "minimum": 0, "maximum": 127 },
                                "start_beat": { "type": "number", "minimum": 0 },
                                "duration_beats": { "type": "number", "minimum": 0.05 },
                                "velocity": { "type": "integer", "minimum": 1, "maximum": 127 }
                            }
                        }
                    }
                }
            }
        },
        {
            "name": "write_drum_pattern",
            "description": "Programs steps in the Drums sequencer (replace, merge, clear, or new mode), optionally setting swing (0–75) and grid subdivision (8, 16, or 32).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "mode": { "type": "string", "enum": ["replace", "merge", "clear", "new"] },
                    "swing": { "type": "integer", "minimum": 0, "maximum": 75 },
                    "grid": { "type": "integer", "enum": [8, 16, 32] },
                    "steps": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "required": ["lane", "step"],
                            "properties": {
                                "lane": { "type": "integer", "minimum": 0 },
                                "step": { "type": "integer", "minimum": 0 },
                                "velocity": { "type": "integer", "minimum": 1, "maximum": 127 },
                                "probability": { "type": "integer", "minimum": 5, "maximum": 100 },
                                "pitch_offset": { "type": "integer", "minimum": -24, "maximum": 24 }
                            }
                        }
                    }
                }
            }
        },
        {
            "name": "set_view",
            "description": "Switches the active view in Jap Studio (arrangement, drums, mpc, mixer).",
            "inputSchema": {
                "type": "object",
                "required": ["view"],
                "properties": {
                    "view": { "type": "string", "enum": ["arrangement", "drums", "mpc", "mixer"] }
                }
            }
        },
        {
            "name": "trigger_mpc_pad",
            "description": "Triggers an MPC pad (0–15 in the current bank) live to audition sounds.",
            "inputSchema": {
                "type": "object",
                "required": ["pad"],
                "properties": {
                    "pad": { "type": "integer", "minimum": 0, "maximum": 15 },
                    "velocity": { "type": "integer", "minimum": 1, "maximum": 127 }
                }
            }
        },
        {
            "name": "run_command",
            "description": "Runs any Jap Studio command-bar command (:command) (e.g. 'play', 'stop', 'metro', 'mon.auto', 'track.insert').",
            "inputSchema": {
                "type": "object",
                "required": ["command"],
                "properties": {
                    "command": { "type": "string" }
                }
            }
        },
        {
            "name": "list_samples",
            "description": "Discovers audio files (.wav, .flac, .mp3, .ogg, .aiff) and saved kits (.haykit) in your real Explorer libraries, ~/.config/hay-daw/kits, or a specific folder. If analyze=true or character is set, analyzes audio (transient, brightness, bands, decay, pitch) for musical selection.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Optional name/path filter (e.g. 'kick', 'snare', 'hat', 'vinyl', 'lofi')." },
                    "kind": { "type": "string", "enum": ["all", "audio", "kit"], "default": "all" },
                    "directory": { "type": "string", "description": "Optional additional folder to search." },
                    "analyze": { "type": "boolean", "default": false, "description": "If true, attaches the acoustic profile (transient, brightness, bands, decay, pitch) to audio results (max 16)." },
                    "character": {
                        "type": "string",
                        "enum": ["soft", "punchy", "dark", "bright", "tonal", "oneshot", "loop"],
                        "description": "Filters audio files by actual acoustic character (implies analysis)."
                    },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 200, "default": 60 }
                }
            }
        },
        {
            "name": "browse_explorer",
            "description": "Browses the library Explorer just like a human: without directory, lists root folders configured in Jap Studio; with directory, lists subfolders, audio samples, MIDI, and .haykit kits at that level (optionally with acoustic profiles via analyze=true).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "directory": { "type": "string", "description": "Folder to inspect. Omit to view Explorer root folders." },
                    "query": { "type": "string", "description": "Optional name filter within that folder." },
                    "analyze": { "type": "boolean", "default": false, "description": "If true, analyzes listed audio samples (max 12) for transient, brightness, bands, and pitch." },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 200, "default": 60 }
                }
            }
        },
        {
            "name": "analyze_sample",
            "description": "Acoustically analyzes one or more audio files (up to 24) off the RT thread and returns their real character: transient strength (weak/soft vs punchy/aggressive), attack/decay in ms, brightness/spectral centroid, sub/low/mid/high balance, peak/RMS/crest, stereo width, fundamental pitch, and a readable musical summary.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Path of an audio file to analyze." },
                    "paths": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "List of paths (up to 24) to compare multiple candidate samples side by side."
                    }
                }
            }
        },
        {
            "name": "add_drum_piece",
            "description": "Loads an audio file as a new piece/row in the Drums/MPC kit so write_drum_pattern can program it.",
            "inputSchema": {
                "type": "object",
                "required": ["path"],
                "properties": {
                    "path": { "type": "string" },
                    "name": { "type": "string" },
                    "choke_group": { "type": "integer", "minimum": 1, "maximum": 64 }
                }
            }
        },
        {
            "name": "load_drum_kit",
            "description": "Loads a full drum kit (.haykit) into Drums/MPC.",
            "inputSchema": {
                "type": "object",
                "required": ["path"],
                "properties": {
                    "path": { "type": "string" }
                }
            }
        },
        {
            "name": "place_drum_pattern",
            "description": "Places a Drums pattern on the Arrangement at a specific beat (creating or reusing Drum lanes) or in the Drums Song matrix.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "pattern_id": { "type": "integer", "minimum": 1, "description": "Pattern ID (defaults to the active pattern)." },
                    "start_beat": { "type": "number", "minimum": 0, "default": 0 },
                    "repeats": { "type": "integer", "minimum": 1, "maximum": 64, "default": 1, "description": "Number of consecutive repeats of the pattern." },
                    "target": { "type": "string", "enum": ["arrangement", "song"], "default": "arrangement" }
                }
            }
        },
        {
            "name": "set_fx_param",
            "description": "Adjusts parameters, bypass, or sidechain of an existing FX on a track or on the Master bus (query fx_id and parameter names/IDs via get_project_state).",
            "inputSchema": {
                "type": "object",
                "required": ["fx_id"],
                "properties": {
                    "track_index": { "type": "integer", "minimum": 0, "description": "Omit to edit an FX on the Master bus." },
                    "fx_id": { "type": "integer", "minimum": 1 },
                    "param": { "description": "Numeric ID or parameter key/name (e.g. 0, 'cutoff', 'mix', 'decay', 'threshold', 'gain')." },
                    "value": { "type": "number" },
                    "params": {
                        "type": "object",
                        "description": "Optional map { clave_o_id: valor } to adjust multiple parameters at once."
                    },
                    "enabled": { "type": "boolean" },
                    "sidechain": { "description": "Sidechain source: 'none', 'drums', or the numeric source track index." }
                }
            }
        },
        {
            "name": "load_sampler_sample",
            "description": "Loads an audio file into a track's Hay Sampler (assigning a Sampler to the track if it does not have one).",
            "inputSchema": {
                "type": "object",
                "required": ["track_index", "path"],
                "properties": {
                    "track_index": { "type": "integer", "minimum": 0 },
                    "path": { "type": "string" }
                }
            }
        },
        {
            "name": "insert_audio_clip",
            "description": "Inserts an audio file (.wav, .flac, .mp3, .ogg) directly as a clip on an Arrangement track (ideal for vinyl textures, rain, or loops).",
            "inputSchema": {
                "type": "object",
                "required": ["track_index", "path"],
                "properties": {
                    "track_index": { "type": "integer", "minimum": 0 },
                    "path": { "type": "string" },
                    "start_beat": { "type": "number", "minimum": 0, "default": 0 }
                }
            }
        },
        {
            "name": "delete_track",
            "description": "Deletes a track from the Arrangement by index.",
            "inputSchema": {
                "type": "object",
                "required": ["track_index"],
                "properties": {
                    "track_index": { "type": "integer", "minimum": 0 }
                }
            }
        },
        {
            "name": "delete_clip",
            "description": "Deletes a MIDI or Audio clip from the Arrangement by clip_id (query IDs via get_project_state).",
            "inputSchema": {
                "type": "object",
                "required": ["clip_id"],
                "properties": {
                    "clip_id": { "type": "integer", "minimum": 1 }
                }
            }
        },
        {
            "name": "export_audio",
            "description": "Starts exporting the Arrangement to an audio file (.wav, .flac, .mp3, .aiff) on disk.",
            "inputSchema": {
                "type": "object",
                "required": ["filename"],
                "properties": {
                    "filename": { "type": "string", "description": "Filename with extension (e.g. 'lofi-beat.wav' or 'lofi-beat.flac')." },
                    "output_dir": { "type": "string", "description": "Optional destination folder." },
                    "sample_rate": { "type": "integer", "enum": [44100, 48000, 96000] },
                    "bits": { "type": "integer", "enum": [16, 24, 32] },
                    "lufs": { "type": "number", "description": "Optional LUFS normalization target (e.g. -14 for YouTube)." }
                }
            }
        }
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn unique_sock() -> PathBuf {
        static N: AtomicU64 = AtomicU64::new(0);
        std::env::temp_dir().join(format!(
            "hay-mcp-test-{}-{}.sock",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ))
    }

    #[test]
    fn mcp_initialize_and_tools_list_return_valid_jsonrpc() {
        let sock = unique_sock();
        let init = handle_jsonrpc_message(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
            &sock,
        )
        .unwrap();
        assert_eq!(init["result"]["protocolVersion"], PROTOCOL_VERSION);
        assert_eq!(init["result"]["serverInfo"]["name"], SERVER_NAME);

        let notif = handle_jsonrpc_message(
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            &sock,
        );
        assert!(notif.is_none());

        let list =
            handle_jsonrpc_message(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#, &sock)
                .unwrap();
        let tools = list["result"]["tools"].as_array().unwrap();
        assert!(tools.len() >= 22);
        assert!(tools.iter().any(|t| t["name"] == "get_project_state"));
        assert!(tools.iter().any(|t| t["name"] == "list_samples"));
        assert!(tools.iter().any(|t| t["name"] == "browse_explorer"));
        assert!(tools.iter().any(|t| t["name"] == "analyze_sample"));
        assert!(tools.iter().any(|t| t["name"] == "add_drum_piece"));
        assert!(tools.iter().any(|t| t["name"] == "place_drum_pattern"));
        assert!(tools.iter().any(|t| t["name"] == "set_fx_param"));
        assert!(tools.iter().any(|t| t["name"] == "export_audio"));
    }

    #[test]
    fn mcp_ipc_roundtrip_communicates_over_unix_socket() {
        let sock = unique_sock();
        let (_host, rx) = McpHost::start_at(sock.clone()).unwrap();
        let worker = thread::spawn(move || {
            let call = rx.recv_timeout(Duration::from_secs(3)).unwrap();
            assert_eq!(call.request.tool, "get_project_state");
            let _ = call.reply.send(IpcResponse {
                ok: true,
                result: json!({ "tempo_bpm": 124.0, "tracks": 2 }),
            });
        });

        let reply = handle_jsonrpc_message(
            r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"get_project_state","arguments":{}}}"#,
            &sock,
        )
        .unwrap();
        worker.join().unwrap();

        assert_eq!(reply["id"], 7);
        assert_eq!(reply["result"]["isError"], false);
        let text = reply["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("124"));
    }
}
