-- Hay Disperser: up to 32-stage all-pass cascade for elastic basses and laser kicks.
return {
    sound_version = 2, api_version = 2, kind = "audio_component", id = "hay.fx.disperser",
    name = "Hay Disperser",
    description = "All-pass phase rotator (1-32 stages) with Frequency, Pinch, stereo Spread, and Dry/Wet.",
    ports = { input = { kind = "audio", channels = 2 }, output = { kind = "audio", channels = 2 } },
    graph = {
        nodes = { {
            id = "disp", primitive = "elevate.phase.disperser",
            parameters = {
                freq = 220.0, amount = 16.0, pinch = 50.0, spread = 0.0, mix = 100.0,
            },
        } },
        edges = { { from = "input", to = "disp" }, { from = "disp", to = "output" } },
    },
    controls = {
        { id = 0, key = "freq", label = "Frequency", kind = "number", scale = "log",
          min = 20, max = 12000, default = 220, step = 1, unit = "Hz",
          targets = { { node = "disp", parameter = "freq" } } },
        { id = 1, key = "amount", label = "Stages", kind = "number",
          min = 1, max = 32, default = 16, step = 1, unit = "x",
          targets = { { node = "disp", parameter = "amount" } } },
        { id = 2, key = "pinch", label = "Pinch", kind = "number",
          min = 0, max = 100, default = 50, step = 1, unit = "%",
          targets = { { node = "disp", parameter = "pinch" } } },
        { id = 3, key = "spread", label = "Spread", kind = "number",
          min = 0, max = 100, default = 0, step = 1, unit = "%",
          targets = { { node = "disp", parameter = "spread" } } },
        { id = 4, key = "mix", label = "Dry/Wet", kind = "number",
          min = 0, max = 100, default = 100, step = 1, unit = "%",
          targets = { { node = "disp", parameter = "mix" } } },
    },
}
