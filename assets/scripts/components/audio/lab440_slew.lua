return {
    api_version = 2, kind = "audio_component", id = "hay.fx.lab440_slew",
    name = "Lab 440 Slew", description = "Smooth an incoming CV with independent rise and fall times. Without CV, tracks the audio level.",
    ports = { input = { kind = "audio", channels = 2 }, output = { kind = "audio", channels = 2 } },
    graph = {
        nodes = { { id = "lab", primitive = "elevate.lab440.slew",
                    parameters = { attack = 4, release = 160 } } },
        edges = { { from = "input", to = "lab" }, { from = "lab", to = "output" } },
    },
    controls = {
        { id = 0, key = "attack", label = "Attack", kind = "number", scale = "log",
          min = 0.1, max = 500, default = 4, step = 0.1, unit = "ms",
          targets = { { node = "lab", parameter = "attack" } } },
        { id = 1, key = "release", label = "Release", kind = "number", scale = "log",
          min = 2, max = 3000, default = 160, step = 1, unit = "ms",
          targets = { { node = "lab", parameter = "release" } } },
    },
}
