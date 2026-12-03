-- PR-02 template: two audio tracks with fader, pan, and Hay Utility.
-- Handles live only for this batch; Rust assigns TrackId on commit.
return {
    { op = "insert_audio", handle = "principal", name = "Lead vocal" },
    { op = "level", track = "principal", value = 75 },
    { op = "pan", track = "principal", value = 45 },
    { op = "fx.insert_utility", track = "principal", name = "Lead Utility", gain = 0.9 },

    { op = "insert_audio", handle = "doble", name = "Double vocal", after = "principal" },
    { op = "level", track = "doble", value = 65 },
    { op = "pan", track = "doble", value = 70 },
    { op = "fx.insert_utility", track = "doble", name = "Double Utility", gain = 0.8 },
}
