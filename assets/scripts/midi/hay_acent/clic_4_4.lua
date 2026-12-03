-- Hay Acent · Click 4/4: turns four notes into a four-beat click guide.
-- Starts on the 4/4 bar containing the first note; preserves their pitches.
local selected = {}
for _, note in ipairs(notes) do
    if note.selected then selected[#selected + 1] = note end
end
if #selected ~= 4 then
    error("Hay Acent · Click 4/4: select exactly four notes")
end
table.sort(selected, function(a, b)
    return a.start < b.start or (a.start == b.start and a.id < b.id)
end)

local bar = 4 * ppq
local start = math.floor(selected[1].start / bar) * bar
if start + bar > length then
    error("Hay Acent · Click 4/4: not enough room for a full bar in the pattern")
end
local duration = math.max(1, math.floor(ppq / 8))
for index, note in ipairs(selected) do
    note.start = start + (index - 1) * ppq
    note.duration = duration
    note.velocity = index == 1 and 112 or 72
end
