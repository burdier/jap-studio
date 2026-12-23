return {
    api_version = 2, kind = "audio_component", id = "hay.fx.lab440_cap_osc",
    name = "Lab 440 Cap Osc", description = "Audio-gated capacitor oscillator. Plug in a CV to control its level instead.",
    ports = { input = { kind = "audio", channels = 2 }, output = { kind = "audio", channels = 2 } },
    graph = {
        nodes = { { id = "lab", primitive = "elevate.lab440.cap_osc",
                    parameters = { freq = 110, shape = 0, saw = 40, mix = 35 } } },
        edges = { { from = "input", to = "lab" }, { from = "lab", to = "output" } },
    },
    controls = {
        { id = 0, key = "freq", label = "Frequency", kind = "number", scale = "log",
          min = 20, max = 8000, default = 110, step = 0.1, unit = "Hz",
          targets = { { node = "lab", parameter = "freq" } } },
        { id = 1, key = "shape", label = "Pulse", kind = "number",
          min = -100, max = 100, default = 0, step = 0.1, unit = "%",
          targets = { { node = "lab", parameter = "shape" } } },
        { id = 2, key = "saw", label = "Saw", kind = "number",
          min = 0, max = 100, default = 40, step = 0.1, unit = "%",
          targets = { { node = "lab", parameter = "saw" } } },
        { id = 3, key = "mix", label = "Dry/Wet", kind = "number",
          min = 0, max = 100, default = 35, step = 0.1, unit = "%",
          targets = { { node = "lab", parameter = "mix" } } },
    },
}
