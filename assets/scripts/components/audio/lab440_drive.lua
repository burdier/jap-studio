return {
    api_version = 2, kind = "audio_component", id = "hay.fx.lab440_drive",
    name = "Lab 440 Drive", description = "Lab 440 asymmetrical drive with dynamic supply sag and DC rejection.",
    ports = { input = { kind = "audio", channels = 2 }, output = { kind = "audio", channels = 2 } },
    graph = {
        nodes = { { id = "lab", primitive = "elevate.lab440.drive",
                    parameters = { push = 48, trim = 0 } } },
        edges = { { from = "input", to = "lab" }, { from = "lab", to = "output" } },
    },
    controls = {
        { id = 0, key = "push", label = "Push", kind = "number",
          min = 0, max = 100, default = 48, step = 0.1, unit = "%",
          targets = { { node = "lab", parameter = "push" } } },
        { id = 1, key = "trim", label = "Output", kind = "number",
          min = -24, max = 12, default = 0, step = 0.1, unit = "dB",
          targets = { { node = "lab", parameter = "trim" } } },
    },
}
