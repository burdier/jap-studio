-- Groups the first two root tracks that already have an instrument.
-- Instances still belong to their tracks; this batch only creates the route.
local members = {}
for _, track in ipairs(tracks) do
    if track.instrument and not track.parent then
        members[#members + 1] = track.id
        if #members == 2 then break end
    end
end
assert(#members == 2, "Two root tracks with an instrument are required")

return {
    { op = "group", handle = "hilo", name = "Thread RR", members = members },
    { op = "hilo.mode", track = "hilo", mode = "round_robin" },
    { op = "fx.insert_utility", track = members[1], name = "Branch A level", gain = 1.0 },
    { op = "fx.insert_utility", track = members[2], name = "Branch B level", gain = 1.0 },
}
