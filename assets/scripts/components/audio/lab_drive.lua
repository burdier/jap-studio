-- One stereo primitive. Assignment, circuit edits and CV amounts are project parameters.
local parameters, controls = {}, {}
local function add(key, label, unit, lo, hi, value, choices)
    parameters[key] = value
    controls[#controls + 1] = {
        id = #controls, key = key, label = label, unit = unit,
        kind = choices and "choice" or "number", choices = choices,
        min = lo, max = hi, default = value, step = choices and 1 or 0.1,
        scale = unit == "Hz" and "log" or nil,
        targets = {{node = "drive", parameter = key}},
    }
end
add("low", "Low", "Hz", 40, 700, 180)
add("high", "High", "Hz", 900, 12000, 3200)
add("mix", "Mix", "%", 0, 100, 80)
add("output", "Output", "dB", -24, 12, 0)
add("feedback", "Feedbk", "%", 0, 70, 0)
add("solo", "Listen", "lane", 0, 3, 0, {"All","1","2","3"})
add("route", "Route", "mode", 0, 2, 0, {"Bands","Serial","Parallel"})
add("order", "Patch", "path", 0, 5, 0, {"ABC","ACB","BAC","BCA","CAB","CBA"})
local function card(key, name, model, drive, bias, cv)
    add(key.."_type", name, "type", 0, 4, model, {"Lab 440","BJT","Valve","Diode","Clean"})
    add(key.."_drive", name.." Drive", "%", 0, 100, drive)
    add(key.."_bias", name.." Bias", "%", -100, 100, bias)
    add(key.."_gain", name.." Level", "dB", -18, 12, 0)
    add(key.."_cv", name.." CV", "%", -100, 100, cv)
end
card("a", "A", 1, 24, 0, 0)
card("b", "B", 2, 42, 8, 25)
card("c", "C", 3, 31, 0, 0)
add("input", "Input", "dB", -18, 18, 0)
-- A session without these keys is a native-rate V1 patch.
add("hq", "Quality", "mode", 0, 1, 0, {"Live", "4×"})
for _, key in ipairs({"a", "b", "c"}) do
    add(key.."_off", string.upper(key).." bypass", "mode", 0, 1, 0, {"Active", "Bypass"})
end
add("punch", "Punch", "%", 0, 100, 0)
-- Missing voicing in a saved chain preserves its original circuit law.
add("warm", "Voicing", "mode", 0, 1, 0, {"Classic","Warm"})
add("body", "Body", "%", 0, 100, 65)
return {
    api_version = 2, kind = "audio_component", id = "hay.fx.lab_drive",
    name = "Lab Drive", description = "Three circuits in bands, series or parallel. Warm separates bass harmonics from the mids. Set Body for weight and Punch for attack.",
    ports = {input = {kind="audio", channels=2}, output = {kind="audio", channels=2}},
    graph = {
        nodes = {{id = "drive", primitive = "elevate.lab440.multidrive", parameters = parameters}},
        edges = {{from="input",to="drive"}, {from="drive",to="output"}},
    },
    controls = controls,
}
