-- A journey is stored as degrees in the clip, never as a list index.
-- Degrees use the parallel major scale. Case sets the third, b/# moves the root.
local presets = {}
local function journey(id, genre, title, mode, degrees, zh_title)
    local name = genre .. " · " .. title
    local function info(major, minor, usage)
        return degrees .. " · " .. (mode == "major" and major or minor) .. " · " .. usage
    end
    presets[#presets + 1] = {
        id = id, group = "harmony", name = name, arguments = {degrees},
        description = info("Major", "Minor", "Fill the clip or use the selected rhythm."),
        translations = {
            es = {name, info("Mayor", "Menor", "Llena el clip o usa el ritmo seleccionado.")},
            fr = {name, info("Majeur", "Mineur", "Remplir le clip ou suivre le rythme sélectionné.")},
            pt = {name, info("Maior", "Menor", "Preencha o clipe ou use o ritmo selecionado.")},
            zh = {genre .. " · " .. zh_title, info("大调", "小调", "填满整个片段或沿用所选节奏。")},
            ja = {name, info("長調", "短調", "クリップ全体または選択したリズムにコードを挿入。")},
        },
    }
end

journey('rap_01', 'Rap', 'Polvo de aguja', 'minor', 'i7 iv9 bVImaj7 v7', '唱针上的灰尘')
journey('rap_02', 'Rap', 'Callejón', 'minor', 'i9 bIIImaj7 iv7 iiø7 bIImaj7', '小巷')
journey('rap_03', 'Rap', 'Radio rota', 'major', 'Imaj7 iii7 bIIImaj7 ii7 V7', '坏掉的收音机')
journey('rap_04', 'Rap', 'Humo azul', 'minor', 'iv7 i7 bVII9 bVImaj7 iv7 V7', '蓝烟')
journey('rap_05', 'Rap', 'Casete gris', 'minor', 'i7 bVIIadd9 iv7 bIII6', '灰色磁带')
journey('rap_06', 'Rap', 'Patio vacío', 'major', 'vi7 IVmaj7 iii7 ii9 iii7', '空院子')
journey('rap_07', 'Rap', 'Toma cruda', 'minor', 'i9 iv7 V7 bVImaj7 bVII7', '原始录音')
journey('rap_08', 'Rap', 'Cinta de humo', 'minor', 'bVImaj7 v7 i7 IV9 bVII7', '烟带')
journey('rap_09', 'Rap', 'Rueda lenta', 'major', 'I6 II7 IVmaj7 iv6', '慢转的车轮')
journey('rap_10', 'Rap', 'Última guagua', 'minor', 'i7 v7 bIIImaj7 iv9 i7 bVII6', '末班巴士')
journey('rap_11', 'Rap', 'Muro de cal', 'minor', 'iadd9 bVI6 iv7 i7 bIImaj7', '石灰墙')
journey('rap_12', 'Rap', 'Frecuencia baja', 'major', 'ii9 iii7 IV6 bVImaj7 V7 Imaj7', '低频')

journey('trap_01', 'Trap', 'Neblina', 'minor', 'i bVI bIII bVII', '薄雾')
journey('trap_02', 'Trap', 'Espejo negro', 'minor', 'iadd9 bIImaj7 i V7', '黑镜')
journey('trap_03', 'Trap', 'Peso muerto', 'minor', 'i bVImaj7 iv Vsus4 V', '重负')
journey('trap_04', 'Trap', 'Luces de túnel', 'minor', 'i v bVIadd9 bII', '隧道灯')
journey('trap_05', 'Trap', 'Cielo violeta', 'minor', 'bVImaj7 bVII iadd9 v bIII', '紫色天空')
journey('trap_06', 'Trap', 'Cámara lenta', 'minor', 'i7 bIIIadd9 bVImaj7 iv bVII', '慢镜头')
journey('trap_07', 'Trap', 'Mal de ojo', 'minor', 'i viidim7 i bVI V7', '邪眼')
journey('trap_08', 'Trap', 'Noche de vidrio', 'major', 'viadd9 iii7 IVmaj7 ii7 Vsus4', '玻璃之夜')
journey('trap_09', 'Trap', 'Sin señal', 'minor', 'i bVII bII bVI V', '无信号')
journey('trap_10', 'Trap', 'Luna partida', 'minor', 'iadd9 bVImaj7 v bVII iv', '残月')
journey('trap_11', 'Trap', 'Frío polar', 'minor', 'i bIII bII iv i v', '极寒')
journey('trap_12', 'Trap', 'Plata líquida', 'minor', 'ivadd9 bVImaj7 i7 bVII bIII V7', '液态白银')

journey('rnb_01', 'R&B', 'Seda', 'major', 'Imaj9 vi9 ii9 IVmaj9 V13', '丝绸')
journey('rnb_02', 'R&B', 'Luz de persiana', 'major', 'IVmaj9 iii7 VI7 ii9 iv6 Imaj7', '百叶窗透光')
journey('rnb_03', 'R&B', 'Cerca del mar', 'minor', 'i9 iv11 bVII13 bIIImaj9 bVImaj7 V7', '海边')
journey('rnb_04', 'R&B', 'Tinta roja', 'minor', 'i9 v7 IV9 iv9', '红墨水')
journey('rnb_05', 'R&B', 'Acércate', 'major', 'ii9 V13 iii7 vi9 IVmaj7 V9', '靠近我')
journey('rnb_06', 'R&B', 'Doble fondo', 'major', 'Imaj7 III7 vi9 v7 I9 IVmaj7 iv9', '暗格')
journey('rnb_07', 'R&B', 'Después de las dos', 'minor', 'bVImaj9 iiø7 V7 i9 bVII9', '两点以后')
journey('rnb_08', 'R&B', 'Mirada larga', 'major', 'Iadd9 IVmaj9 iii7 VI9 ii11 iv9 V7', '凝望')
journey('rnb_09', 'R&B', 'Cortina blanca', 'major', 'vi9 V6 IVmaj7 iv6 iii7 VI7', '白窗帘')
journey('rnb_10', 'R&B', 'Paso de seda', 'minor', 'iv9 bVII9 i7 bIIImaj9 iv7 V7', '轻盈舞步')
journey('rnb_11', 'R&B', 'Piel de luna', 'major', 'Imaj9 bIIImaj7 ii9 V9 vi7', '月光肌肤')
journey('rnb_12', 'R&B', 'Media voz', 'major', 'IVmaj7 #ivdim7 iii9 VI7 ii7 V13 I6', '轻声')

journey('drill_01', 'Drill', 'Escalera fría', 'minor', 'i bII i viidim7', '冰冷楼梯')
journey('drill_02', 'Drill', 'Bajo llave', 'minor', 'i iv bII V', '锁住')
journey('drill_03', 'Drill', 'Cero luz', 'minor', 'i bV iv i bII', '漆黑')
journey('drill_04', 'Drill', 'Vidrio molido', 'minor', 'i bVI bVII bII i', '碎玻璃')
journey('drill_05', 'Drill', 'La cornisa', 'minor', 'i bIII iiø7 viidim7', '窗台')
journey('drill_06', 'Drill', 'Punto ciego', 'minor', 'i V bVI iv bII', '盲点')
journey('drill_07', 'Drill', 'Grieta', 'minor', 'iadd9 bII bVI bV V', '裂缝')
journey('drill_08', 'Drill', 'Alambre', 'minor', 'iv i bIII bII i viidim7', '铁丝')
journey('drill_09', 'Drill', 'Calle sin salida', 'minor', 'i bVII iv bV iv V7', '死胡同')
journey('drill_10', 'Drill', 'Sombra doble', 'minor', 'i bII bVII v', '双重影子')
journey('drill_11', 'Drill', 'Piso trece', 'minor', 'i viidim bVI bII iv', '十三楼')
journey('drill_12', 'Drill', 'Hielo seco', 'minor', 'i iv i bVI bV bII', '干冰')

journey('neo_soul_01', 'Neo soul', 'Madera tibia', 'major', 'Imaj9 #idim7 ii11 V13 iii9 VI7', '温暖木纹')
journey('neo_soul_02', 'Neo soul', 'Taza de barro', 'minor', 'i11 IV13 bIIImaj9 bVImaj7 iiø7 V7', '陶杯')
journey('neo_soul_03', 'Neo soul', 'Dorado mate', 'major', 'IVmaj9 iv9 bVII13 Imaj9 III7 vi9', '哑光金')
journey('neo_soul_04', 'Neo soul', 'Escarcha', 'major', 'ii11 bIIImaj9 III7 vi9 IVmaj9 V13', '霜花')
journey('neo_soul_05', 'Neo soul', 'Café de tarde', 'major', 'Imaj9 v9 I13 IVmaj9 bVII9 iii7 VI7', '午后咖啡')
journey('neo_soul_06', 'Neo soul', 'Isla flotante', 'minor', 'i9 bIImaj9 bIIImaj7 iv11 bVII13 bVImaj9', '浮岛')
journey('neo_soul_07', 'Neo soul', 'Pétalo', 'major', 'Imaj7 bIImaj7 ii9 V13 IVmaj9 iv6', '花瓣')
journey('neo_soul_08', 'Neo soul', 'Sol de invierno', 'major', 'vi11 II9 ii9 bVII13 Imaj9', '冬日暖阳')
journey('neo_soul_09', 'Neo soul', 'Terciopelo', 'minor', 'iv11 v9 bVImaj9 bIImaj7 i9', '天鹅绒')
journey('neo_soul_10', 'Neo soul', 'Bruma rosa', 'major', 'iii9 bIII9 ii11 V13 Imaj7 VI9', '粉雾')
journey('neo_soul_11', 'Neo soul', 'Panal', 'major', 'IVmaj9 iii9 bIIImaj9 ii9 V9 Imaj9', '蜂巢')
journey('neo_soul_12', 'Neo soul', 'Gota de miel', 'minor', 'i9 bVII13 bVImaj9 iv11 bII9 V7', '一滴蜂蜜')

journey('reggaeton_01', 'Reguetón', 'Malecón', 'minor', 'i iv bVII bIII bVII bVI V', '滨海大道')
journey('reggaeton_02', 'Reguetón', 'Arena caliente', 'major', 'I V vi IV ii V', '热沙')
journey('reggaeton_03', 'Reguetón', 'Playa de noche', 'minor', 'i bVII bVI bVII', '夜晚的海滩')
journey('reggaeton_04', 'Reguetón', 'La curva', 'minor', 'i bIII bVII iv V', '弯道')
journey('reggaeton_05', 'Reguetón', 'Por la orilla', 'major', 'IVadd9 I vi Vsus4 V', '沿着海岸')
journey('reggaeton_06', 'Reguetón', 'Un chin más', 'minor', 'i v bVII bVI iv V', '再来一点')
journey('reggaeton_07', 'Reguetón', 'Pasito corto', 'major', 'vi IV I iii IV V', '小碎步')
journey('reggaeton_08', 'Reguetón', 'Guayaba', 'minor', 'i iv bVI bVII iv V7', '番石榴')
journey('reggaeton_09', 'Reguetón', 'A la fresca', 'major', 'I iii vi IV I V', '乘凉')
journey('reggaeton_10', 'Reguetón', 'Noche de patio', 'minor', 'bVI bVII i bIII iv i', '庭院之夜')
journey('reggaeton_11', 'Reguetón', 'Salitre', 'minor', 'iadd9 bVII bIII v iv bVII', '盐霜')
journey('reggaeton_12', 'Reguetón', 'Coco frío', 'major', 'I IV vi iii ii V7', '冰椰子')

journey('bachata_01', 'Bachata', 'Requinto', 'minor', 'i iv V7 i bVI iv V7', '高音吉他')
journey('bachata_02', 'Bachata', 'Kilómetro doce', 'major', 'I I7 IV V7 iii vi ii V7', '十二公里')
journey('bachata_03', 'Bachata', 'Carta sin sello', 'minor', 'i bVII7 bIII iv i V7', '未贴邮票的信')
journey('bachata_04', 'Bachata', 'Silla vacía', 'major', 'I III7 vi IV V7 I', '空椅子')
journey('bachata_05', 'Bachata', 'Desvelo', 'minor', 'i i7 IV7 iv bIII V7', '失眠')
journey('bachata_06', 'Bachata', 'Farol de esquina', 'major', 'IV I II7 V7 I I7', '街角路灯')
journey('bachata_07', 'Bachata', 'Mi balcón', 'minor', 'i I7 iv bVII7 bIII bVI V7', '我的阳台')
journey('bachata_08', 'Bachata', 'Flor de cayena', 'major', 'I IV iv6 I VI7 ii V7', '扶桑花')
journey('bachata_09', 'Bachata', 'Café colado', 'minor', 'i bVI bVII bIII iv iiø7 V7', '滤泡咖啡')
journey('bachata_10', 'Bachata', 'Vuelve temprano', 'major', 'I vi IV II7 V7 I V7', '早点回来')
journey('bachata_11', 'Bachata', 'Carretera vieja', 'minor', 'iv V7 i bVII bVI iv V7 i', '老公路')
journey('bachata_12', 'Bachata', 'Dos mecedoras', 'major', 'I6 V7 I I7 IV ii V7', '两把摇椅')

journey('jazz_01', 'Jazz', 'Mesa redonda', 'major', 'ii7 V7 Imaj7 VI7', '圆桌')
journey('jazz_02', 'Jazz', 'Andén de noche', 'minor', 'iiø7 V7 i6 III7 iv7 V7', '夜晚的站台')
journey('jazz_03', 'Jazz', 'Cristal ahumado', 'major', 'Imaj7 bIII7 ii7 bII7', '烟色玻璃')
journey('jazz_04', 'Jazz', 'Círculo abierto', 'major', 'iii7 VI7 ii9 V13 Imaj7 IVmaj7 viiø7 III7', '开放的圆')
journey('jazz_05', 'Jazz', 'Taxi amarillo', 'major', 'I6 iv7 bVII7 Imaj7 vi7 II7', '黄色出租车')
journey('jazz_06', 'Jazz', 'Cambio de vía', 'minor', 'i7 IV7 iv7 bVII7 bIIImaj7 iiø7 V7', '转轨')
journey('jazz_07', 'Jazz', 'Quinta mesa', 'major', 'Imaj7 I7 IVmaj7 #ivdim7 I6 VI7 ii7 V7', '第五桌')
journey('jazz_08', 'Jazz', 'Boca del metro', 'major', 'ii9 bII7 Imaj7 bVI7 V7', '地铁口')
journey('jazz_09', 'Jazz', 'Azotea', 'minor', 'i6 bVI7 iiø7 V7 i7 I7 iv7', '屋顶')
journey('jazz_10', 'Jazz', 'Otra ronda', 'major', 'IVmaj7 iv6 iii7 bIII7 ii7 V7 I6', '再来一轮')
journey('jazz_11', 'Jazz', 'Reloj de bolsillo', 'minor', 'iv9 bVII13 bIIImaj7 VI7 iiø7 bII7 i6', '怀表')
journey('jazz_12', 'Jazz', 'Contraluz', 'major', 'Imaj9 viiø7 III7 vi7 #ivø7 VII7 iii7 VI7', '逆光')

journey('gospel_01', 'Gospel', 'Amanecer', 'major', 'I IV I6 V7 vi IV I', '黎明')
journey('gospel_02', 'Gospel', 'Coro de patio', 'major', 'I6 III7 vi7 I7 IVmaj7 V7 I', '庭院合唱')
journey('gospel_03', 'Gospel', 'Manos arriba', 'major', 'IV I IV #ivdim7 I6 V7 I', '举起双手')
journey('gospel_04', 'Gospel', 'Voces de barrio', 'major', 'I VI7 ii7 V7 I7 IV iv6 I', '街坊之声')
journey('gospel_05', 'Gospel', 'Paso firme', 'major', 'Iadd9 ii7 iii7 IV6 iv6 I', '坚定的脚步')
journey('gospel_06', 'Gospel', 'Puerta ancha', 'major', 'IVmaj7 iii7 vi7 II7 ii7 V7 I6', '宽门')
journey('gospel_07', 'Gospel', 'Desde el fondo', 'minor', 'i7 iv7 bVImaj7 bVII I', '来自深处')
journey('gospel_08', 'Gospel', 'Luz del balcón', 'major', 'I IV7 I vi7 II9 V13 I', '阳台灯光')
journey('gospel_09', 'Gospel', 'Coro y respuesta', 'major', 'I7 IV7 I7 V7 IV7 I6', '一唱一和')
journey('gospel_10', 'Gospel', 'Juntos', 'major', 'I6 #idim7 ii9 V7 iii7 IVmaj7 I', '在一起')
journey('gospel_11', 'Gospel', 'Sol de frente', 'major', 'I IV vi7 bVII9 IV I', '迎着阳光')
journey('gospel_12', 'Gospel', 'Abrazo largo', 'major', 'ii7 iii7 IVmaj7 IV7 I6 Vsus4 V7 Iadd9', '长久的拥抱')

local floor, min, max, abs = math.floor, math.min, math.max, math.abs
local degrees = {I=0, II=2, III=4, IV=5, V=7, VI=9, VII=11}
-- Shell voicings omit the fifth on 11ths and 13ths to leave room for the color.
local function parse(token)
    local accidental, roman, suffix = token:match("^([b#]?)([ivIV]+)(.*)$")
    local step = roman and degrees[roman:upper()]
    if not step or (roman ~= roman:upper() and roman ~= roman:lower()) then
        error("Unknown degree " .. token)
    end
    local third = roman == roman:lower() and 3 or 4
    local tones = ({
        [""]={third,7}, ["6"]={third,7,9}, ["7"]={third,7,10}, maj7={third,7,11},
        add9={third,7,14}, ["9"]={third,7,10,14}, maj9={third,7,11,14},
        ["11"]={third,10,14,17}, ["13"]={third,10,14,21},
        sus2={2,7}, sus4={5,7}, dim={3,6}, dim7={3,6,9}, ["ø7"]={3,6,10},
    })[suffix]
    if not tones then error("Unknown chord " .. token) end
    step = step + (accidental == "b" and -1 or accidental == "#" and 1 or 0)
    return {step=step, tones=tones}
end

-- Choose the closest bass octave. Keep the upper voices near the previous
-- chord by considering inversions above the bass, with a soft register limit.
local function voicing(chord, tonic, anchor, prev)
    local target = prev and (prev[1] * 0.6 + anchor * 0.4) or anchor
    local root = tonic + chord.step
    root = root + 12 * floor((target - root + 6) / 12)
    local tones = chord.tones
    local best = {root}
    for _, interval in ipairs(tones) do best[#best+1] = root + interval end
    if not prev then return best end
    local score = math.huge
    local upper = {}
    for i, interval in ipairs(tones) do upper[i] = interval % 12 end
    table.sort(upper)
    for first=1,#upper do
        for octave=0,1 do
            local candidate, cost, last = {root}, 0, root
            for j=1,#upper do
                local k = (first + j - 2) % #upper + 1
                local p = root + upper[k] + 12 * octave
                if p <= last then p = p + 12 end
                local ref = prev[j+1] or (prev[#prev] + 3)
                cost = cost + abs(p - ref) + 0.25 * abs(p - anchor - tones[j])
                candidate[j+1], last = p, p
            end
            if cost < score then best, score = candidate, cost end
        end
    end
    return best
end

-- Only unselected voices are fixed. Look for space in the next octave when
-- a proposed voice would retrigger a held key or cut an untouched note short.
-- Attacks are visited in time order, so each lane can advance a single cursor.
local function available(lanes, pitch, start, stop)
    local lane = lanes and lanes[pitch]
    if not lane then return true end
    local item = lane[lane.cursor]
    while item and item.start + item.duration <= start do
        lane.cursor = lane.cursor + 1
        item = lane[lane.cursor]
    end
    return not item or item.start >= stop
end

local function run(ctx, params)
    local progression = {}
    for token in params.degrees:gmatch("%S+") do
        if #progression >= 32 then error("Use at most 32 chords.") end
        progression[#progression+1] = parse(token)
    end
    if #progression == 0 then error("Enter chord degrees, e.g. i bVI bIII bVII.") end

    -- Keep the host rows in ID order. Each instrument gets its own phrase.
    local lines, order, fixed = {}, {}, {}
    for _, n in ipairs(ctx.notes) do
        if n.selected then
            local line = lines[n.instrument]
            if not line then
                line = {}
                lines[n.instrument] = line
                order[#order+1] = line
            end
            line[#line+1] = n
        else
            local lanes = fixed[n.instrument] or {}
            fixed[n.instrument] = lanes
            local lane = lanes[n.pitch] or {cursor=1}
            lanes[n.pitch] = lane
            lane[#lane+1] = n
        end
    end
    local function add(source, pitch, start, duration)
        if #ctx.notes + #ctx.new_notes >= 16384 then
            error("Too many generated notes. Select a shorter phrase.")
        end
        ctx.new_notes[#ctx.new_notes+1] = {
            source_id=source.id, pitch=pitch, start=start, duration=duration, selected=false,
        }
    end
    for _, line in ipairs(order) do
        table.sort(line, function(a,b)
            if a.start ~= b.start then return a.start < b.start end
            if a.pitch ~= b.pitch then return a.pitch < b.pitch end
            return a.id < b.id
        end)
        local lanes = fixed[line[1].instrument]
        for _, lane in pairs(lanes or {}) do
            table.sort(lane, function(a,b) return a.start < b.start end)
        end
        local anchor = max(36, min(72, line[1].pitch))
        local single = line[1].start == line[#line].start
        local previous, index, first = nil, 1, 1
        while first <= #line do
            local last, seed = first, line[first]
            local start, span = seed.start, seed.duration
            while last < #line and line[last+1].start == start do
                last = last + 1
                span = max(span, line[last].duration)
            end
            if line[last+1] then span = min(span, line[last+1].start - start) end
            local count = single and #progression or 1
            if span < count then error("Lengthen the guide note to fit all the chords.") end
            for part=1,count do
                local at = start + floor(span * (part - 1) / count)
                local duration = start + floor(span * part / count) - at
                local notes = voicing(progression[index], ctx.scale.root, anchor, previous)
                -- An existing chord counts as one attack. Reuse its note IDs,
                -- doubling chord tones up an octave when it has extra voices.
                local voices = max(#notes, last - first + 1)
                local top = -1
                for j=1,voices do
                    local pitch = notes[(j-1) % #notes + 1]
                    while pitch <= top or not available(lanes, pitch, at, at + duration) do
                        pitch = pitch + 12
                    end
                    if pitch > 127 then error("Select a thinner chord or lower register.") end
                    top = pitch
                    local row = first + j - 1
                    local source = row <= last and line[row] or seed
                    if part == 1 and row <= last then
                        source.pitch, source.duration = pitch, duration
                    else
                        add(source, pitch, at, duration)
                    end
                end
                previous, index = notes, index % #progression + 1
            end
            first = last + 1
        end
    end
end

return {
    api_version = 1,
    id = "hay.midi.harmonic_journeys",
    name = "Harmonic journeys · custom degrees",
    description = "Set the piano roll root, then select a held note for a whole progression or draw a rhythm. Each new attack advances one chord.",
    parameters = {{
        key = "degrees", label = "Degrees", kind = "text", default = "i bVI bIII bVII",
        hint = "Space-separated degrees relative to major. Uppercase major, lowercase minor. Try ii7 V7 Imaj9.",
    }},
    presets = presets,
    run = run,
}
