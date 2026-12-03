-- Stores the trigger probability: the player decides whether to fire on each loop.
for _, note in ipairs(notes) do
    if note.selected then note.probability = amount end
end
