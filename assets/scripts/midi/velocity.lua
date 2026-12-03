-- Sets the MIDI velocity of selected notes (or all notes if none are selected).
for _, note in ipairs(notes) do
    if note.selected then
        note.velocity = value
    end
end
