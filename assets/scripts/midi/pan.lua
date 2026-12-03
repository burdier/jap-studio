-- Per-note panning; the host adapts the expression to the supported backend.
for _, note in ipairs(notes) do
    if note.selected then note.pan = pan end
end
