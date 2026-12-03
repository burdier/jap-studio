-- Release velocity: the instrument decides its audible response.
for _, note in ipairs(notes) do
    if note.selected then note.release_velocity = value end
end
