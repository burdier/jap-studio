-- Hay Erosion: phase modulation with Sine FM, Noise, and Wide Noise for texture and grit.
return {
    sound_version = 2, api_version = 2, kind = "audio_component", id = "hay.fx.erosion",
    name = "Hay Erosion",
    description = "Phase degrader with Sine FM, Noise, and Wide Noise for snares, hats, basses, and risers.",
    ports = { input = { kind = "audio", channels = 2 }, output = { kind = "audio", channels = 2 } },
    graph = {
        nodes = { {
            id = "ero", primitive = "elevate.texture.erosion",
            parameters = {
                mode = 1.0, freq = 3500.0, width = 1.5, amount = 35.0, mix = 100.0,
            },
        } },
        edges = { { from = "input", to = "ero" }, { from = "ero", to = "output" } },
    },
    controls = {
        { id = 0, key = "mode", label = "Mode", kind = "choice",
          choices = { "Sine FM", "Noise", "Wide Noise" },
          min = 0, max = 2, default = 1, step = 1, unit = "tipo",
          targets = { { node = "ero", parameter = "mode" } } },
        { id = 1, key = "freq", label = "Frequency", kind = "number", scale = "log",
          min = 200, max = 18000, default = 3500, step = 10, unit = "Hz",
          targets = { { node = "ero", parameter = "freq" } } },
        { id = 2, key = "width", label = "Width Q", kind = "number", scale = "log",
          min = 0.2, max = 8.0, default = 1.5, step = 0.1, unit = "Q",
          targets = { { node = "ero", parameter = "width" } } },
        { id = 3, key = "amount", label = "Amount", kind = "number",
          min = 0, max = 100, default = 35, step = 1, unit = "%",
          targets = { { node = "ero", parameter = "amount" } } },
        { id = 4, key = "mix", label = "Dry/Wet", kind = "number",
          min = 0, max = 100, default = 100, step = 1, unit = "%",
          targets = { { node = "ero", parameter = "mix" } } },
    },
}
