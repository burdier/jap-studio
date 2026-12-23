return {
    api_version = 2, kind = "audio_component", id = "hay.fx.lab440_rc_env",
    name = "Lab 440 RC Env", description = "Attack and release envelope triggered by an audio threshold. Main passes through.",
    ports = { input = { kind = "audio", channels = 2 }, output = { kind = "audio", channels = 2 } },
    graph = {
        nodes = { { id = "lab", primitive = "elevate.lab440.rc_env",
                    parameters = { attack = 4, release = 160, threshold = -24 } } },
        edges = { { from = "input", to = "lab" }, { from = "lab", to = "output" } },
    },
    controls = {
        { id = 0, key = "attack", label = "Attack", kind = "number", scale = "log",
          min = 0.1, max = 500, default = 4, step = 0.1, unit = "ms",
          targets = { { node = "lab", parameter = "attack" } } },
        { id = 1, key = "release", label = "Release", kind = "number", scale = "log",
          min = 2, max = 3000, default = 160, step = 1, unit = "ms",
          targets = { { node = "lab", parameter = "release" } } },
        { id = 2, key = "threshold", label = "Threshold", kind = "number",
          min = -72, max = 0, default = -24, step = 0.1, unit = "dB",
          targets = { { node = "lab", parameter = "threshold" } } },
    },
}
