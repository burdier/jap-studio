-- Hay Acent · Crescendo: velocity from 48 to 112 in chronological order.
-- Chords count as a single onset. A single onset receives 112.
local selected = {}
for _, note in ipairs(notes) do
    if note.selected then selected[#selected + 1] = note end
end
table.sort(selected, function(a, b)
    return a.start < b.start or (a.start == b.start and a.id < b.id)
end)

local previous, count = nil, 0
for _, note in ipairs(selected) do
    if note.start ~= previous then
        count = count + 1
        previous = note.start
    end
end

local pulse = -1
previous = nil
for _, note in ipairs(selected) do
    if note.start ~= previous then
        pulse = pulse + 1
        previous = note.start
    end
    note.velocity = count == 1 and 112 or math.floor(48 + 64 * pulse / (count - 1) + 0.5)
end
