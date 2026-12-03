-- Example: accents selected notes. Without a selection, accents the whole clip.
for _, note in ipairs(notes) do
    if note.selected then
        note.velocity = math.min(127, note.velocity + 12)
    end
end
