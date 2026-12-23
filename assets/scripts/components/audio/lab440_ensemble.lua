return {
    api_version = 2, kind = "audio_component", id = "hay.fx.lab440_ensemble",
    name = "Lab 440 Ensemble", description = "Two variable-clock bucket delays. Preserves the mono center.",
    ports = { input = { kind = "audio", channels = 2 }, output = { kind = "audio", channels = 2 } },
    graph = {
        nodes = { { id = "lab", primitive = "elevate.lab440.ensemble",
                    parameters = { mix = 60, speed = 0.3 } } },
        edges = { { from = "input", to = "lab" }, { from = "lab", to = "output" } },
    },
    controls = {
        { id = 0, key = "mix", label = "Width", kind = "number",
          min = 0, max = 100, default = 60, step = 0.1, unit = "%",
          targets = { { node = "lab", parameter = "mix" } } },
        { id = 1, key = "speed", label = "Speed", kind = "number", scale = "log",
          min = 0.12, max = 2, default = 0.3, step = 0.01, unit = "Hz",
          targets = { { node = "lab", parameter = "speed" } } },
    },
}
