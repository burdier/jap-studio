-- Absolute cuts on the pattern grid; preserves both ends.
-- Rust validates the cuts, assigns new IDs, and propagates selection and mute state.
for _, note in ipairs(notes) do
    if note.selected then
        note.cuts = {}
        local boundary = (note.start // grid_ticks + 1) * grid_ticks
        while boundary < note.start + note.duration do
            note.cuts[#note.cuts + 1] = boundary
            boundary = boundary + grid_ticks
        end
    end
end
