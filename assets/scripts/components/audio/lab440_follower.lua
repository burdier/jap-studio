return {
    api_version = 2, kind = "audio_component", id = "hay.fx.lab440_follower",
    name = "Lab 440 Follower", description = "Stereo peak envelope follower. Main passes through. Patch Env CV to Cut CV.",
    ports = { input = { kind = "audio", channels = 2 }, output = { kind = "audio", channels = 2 } },
    graph = {
        nodes = { { id = "lab", primitive = "elevate.lab440.follower",
                    parameters = { attack = 4, release = 160, sense = 12 } } },
        edges = { { from = "input", to = "lab" }, { from = "lab", to = "output" } },
    },
    controls = {
        { id = 0, key = "attack", label = "Attack", kind = "number", scale = "log",
          min = 0.1, max = 500, default = 4, step = 0.1, unit = "ms",
          targets = { { node = "lab", parameter = "attack" } } },
        { id = 1, key = "release", label = "Release", kind = "number", scale = "log",
          min = 2, max = 3000, default = 160, step = 1, unit = "ms",
          targets = { { node = "lab", parameter = "release" } } },
        { id = 2, key = "sense", label = "Sensitivity", kind = "number",
          min = -24, max = 36, default = 12, step = 0.1, unit = "dB",
          targets = { { node = "lab", parameter = "sense" } } },
    },
}
