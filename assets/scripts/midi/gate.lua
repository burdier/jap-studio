-- amount=100 preserves duration; 50 shortens each note to half.
for _, note in ipairs(notes) do
    if note.selected then
        note.duration = math.max(1, math.floor(note.duration * amount / 100))
    end
end
