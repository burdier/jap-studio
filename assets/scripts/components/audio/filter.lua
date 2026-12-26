-- Native FunDSP SVF filter + parametric EQ; Lua describes the graph and its controls.
return {
    sound_version = 2, api_version = 2, kind = "audio_component", id = "hay.fx.filter",
    name = "Hay Filter", description = "Stereo filter and parametric EQ (LP, HP, BP, Notch, Bell, Low/High Shelf); FunDSP engine.",
    ports = { input = { kind = "audio", channels = 2 }, output = { kind = "audio", channels = 2 } },
    graph = {
        nodes = { { id = "filter", primitive = "elevate.filter.svf",
                    parameters = { cutoff = 1000, resonance = 0.707, mode = 0, gain = 0 } } },
        edges = { { from = "input", to = "filter" }, { from = "filter", to = "output" } },
    },
    response_node = "filter",
    controls = {
        { id = 0, key = "cutoff", label = "Frequency", kind = "number", scale = "log",
          min = 20, max = 20000, default = 1000, step = 1, unit = "Hz",
          targets = { { node = "filter", parameter = "cutoff" } } },
        { id = 1, key = "resonance", label = "Q / Res", kind = "number",
          min = 0.5, max = 10, default = 0.707, step = 0.01, unit = "Q",
          targets = { { node = "filter", parameter = "resonance" } } },
        { id = 2, key = "mode", label = "Type", kind = "choice",
          choices = { "LP", "HP", "BP", "Notch", "Bell", "LowS", "HighS" },
          min = 0, max = 6, default = 0, step = 1, unit = "tipo",
          targets = { { node = "filter", parameter = "mode" } } },
        { id = 3, key = "gain", label = "Gain", kind = "number",
          min = -18, max = 18, default = 0, step = 0.1, unit = "dB",
          targets = { { node = "filter", parameter = "gain" } } },
    },
}
