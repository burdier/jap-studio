-- PR-08: musical transformation example. Change this interval before loading.
-- NoteOn/NoteOff identity and pairing belong to the host.
local semitones = 7

return function(kind, channel, data1, data2, offset)
    if kind == 1 or kind == 2 then
        data1 = data1 + semitones
        if data1 < 0 or data1 > 127 then
            error("Transposer: note out of MIDI range")
        end
    end
    return kind, channel, data1, data2, offset
end
