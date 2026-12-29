-- Preset arguments select operations below. One phrase per instrument.
local floor, min, max = math.floor, math.min, math.max
local function bounded(x, a, b) return max(a, min(b, floor(x + 0.5))) end

-- Walk the actual scale. With no scale restriction use conventional intervals.
local chromatic = { 2, 4, 5, 7, 9, 10, 12, 14 }
local function degree(scale, p, steps)
    local mask, direction = scale.intervals, steps < 0 and -1 or 1
    if mask == 0 or mask == 4095 then return p + direction * chromatic[math.abs(steps)] end
    local remaining = math.abs(steps)
    for _ = 1, 127 do
        p = p + direction
        if p < 0 or p > 127 then break end
        if floor(mask / 2 ^ ((p - scale.root) % 12)) % 2 == 1 then
            remaining = remaining - 1
            if remaining == 0 then return p end
        end
    end
    return nil
end

-- Resolve additions against all original voices, including unselected notes.
-- Per-pitch cursors keep the search linear once the new attacks are sorted.
local function commit_additions(ctx, planned)
    if #planned == 0 then return end
    local lanes = {}
    local function lane_for(instrument, pitch)
        local voices = lanes[instrument] or {}
        lanes[instrument] = voices
        voices[pitch] = voices[pitch] or { index = 1, free = 0 }
        return voices[pitch]
    end
    for _, n in ipairs(ctx.notes) do
        local lane = lane_for(n.instrument, n.pitch)
        lane[#lane + 1] = n
    end
    table.sort(planned, function(a, b)
        if a.start ~= b.start then return a.start < b.start end
        return a.source_id < b.source_id
    end)
    for _, n in ipairs(planned) do
        local lane = lane_for(n.instrument, n.pitch)
        local next_note = lane[lane.index]
        while next_note and next_note.start <= n.start do
            lane.free = max(lane.free, next_note.start + next_note.duration)
            lane.index = lane.index + 1
            next_note = lane[lane.index]
        end
        if n.start >= lane.free then
            if next_note then n.duration = min(n.duration, next_note.start - n.start) end
            lane.free = n.start + n.duration
            n.instrument = nil -- The host inherits instrument and expression from source_id.
            ctx.new_notes[#ctx.new_notes + 1] = n
        end
    end
end

-- First number is the subdivision count, followed by retrigger positions.
local rolls = {
    [13] = {3, 2}, [14] = {3, 1, 2},
    [15] = {16, 8, 12, 14, 15}, [16] = {16, 1, 2, 4, 8},
    [17] = {8, 3, 4, 6}, [18] = {16, 3, 6, 10, 12},
    [19] = {12, 3, 5, 7, 9, 10, 11}, [20] = {16, 2, 4, 6, 8, 10, 12, 13, 14, 15},
}
local function roll(note, pattern)
    local cuts, previous = {}, note.start
    for j = 2, #pattern do
        local t = note.start + floor(note.duration / pattern[1] * pattern[j])
        if t > previous and t < note.start + note.duration then
            cuts[#cuts + 1], previous = t, t
        end
    end
    note.cuts = cuts
end

local function express(n, r, t, beat, attack, pos, count)
    local delta = 0
    if r == 32 then delta = 32 * t - 16
    elseif r == 33 then delta = 16 - 32 * t
    elseif r == 34 then delta = 25 * math.sin(t * math.pi) - 10
    elseif r == 35 then delta = floor(beat * 4 + 0.5) % 8 == 4 and 14 or -5
    elseif r == 36 then delta = attack % 2 == 0 and 3 or -22
    elseif r == 37 then
        local pulse = floor(beat * 4 + 0.5) % 16
        delta = (pulse == 0 or pulse == 6 or pulse == 12) and 13 or -8
    elseif r == 38 then delta = pos == count - 1 and 9 or -11
    elseif r == 39 then delta = pos == 0 and 11 or -7
    elseif r == 40 and count > 1 then
        n.pan = bounded(56 * pos / (count - 1) - 28, -64, 63)
    end
    n.velocity = bounded(n.velocity + delta, 1, 127)
end

local function run(ctx, params)
    local r, q, notes, planned = params.recipe, ctx.ppq, {}, {}
    for _, n in ipairs(ctx.notes) do
        if n.selected then notes[#notes + 1] = n end
    end
    if #notes == 0 then return end
    table.sort(notes, function(a, b)
        if a.instrument ~= b.instrument then return a.instrument < b.instrument end
        if a.start ~= b.start then return a.start < b.start end
        if a.pitch ~= b.pitch then return a.pitch < b.pitch end
        return a.id < b.id
    end)
    local function add(source, pitch, start, duration)
        if not pitch or pitch < 0 or pitch > 127 or start < 0 or start >= ctx.length then return end
        duration = min(duration, ctx.length - start)
        if duration < 1 then return end
        if #planned + #ctx.notes >= 16384 then error("Too many generated notes. Select a shorter phrase.") end
        planned[#planned + 1] = {
            source_id = source.id, instrument = source.instrument, selected = false,
            pitch = pitch, start = start, duration = duration,
        }
    end
    local function step(n, k) return degree(ctx.scale, n.pitch, k) end
    local function harmony(n, k) add(n, step(n, k), n.start, n.duration) end
    local first = 1
    while first <= #notes do
        local last, attack = first, 0
        while last < #notes and notes[last + 1].instrument == notes[first].instrument do last = last + 1 end
        local beginning, ending = notes[first].start, notes[last].start
        local a = first
        while a <= last do
            local b, low = a, notes[a]
            local at, span = low.start, low.duration
            while b < last and notes[b + 1].start == at do
                b = b + 1
                span = min(span, notes[b].duration)
            end
            local high, count = notes[b], b - a + 1
            local next_at = b < last and notes[b + 1].start or ctx.length
            local time = ending > beginning and (at - beginning) / (ending - beginning) or 0
            if r == 1 then harmony(high, 2)
            elseif r == 2 then harmony(low, -2)
            elseif r == 3 then harmony(high, 5)
            elseif r == 4 then add(low, low.pitch - 12, at, low.duration)
            elseif r == 5 then
                local delay = min(floor(q / 32), floor(high.duration / 3))
                add(high, high.pitch + 12, at + delay, high.duration - delay)
            elseif r == 6 then
                harmony(low, 4)
                add(low, low.pitch + 12, at, low.duration)
            elseif r == 7 or r == 9 then
                harmony(low, 2)
                harmony(low, r == 7 and 8 or 6)
            elseif r == 8 then
                harmony(low, 3)
                local fourth = step(low, 3)
                if fourth then add(low, degree(ctx.scale, fourth, 3), at, low.duration) end
            elseif r == 10 and low.duration >= 8 then
                local unit, p = low.duration / 8, low.pitch - 12
                if p >= 0 then
                    add(low, p, at, floor(2 * unit))
                    add(low, degree(ctx.scale, p, 4), at + floor(3 * unit), floor(2 * unit))
                    add(low, p, at + floor(6 * unit), floor(1.5 * unit))
                end
            elseif r == 11 then
                add(high, step(high, -5), at + floor(q * 3 / 4), min(high.duration, floor(q / 2)))
            elseif r == 12 then
                local p = low.pitch - 12
                if p >= 0 then
                    add(low, degree(ctx.scale, p, -1), at - floor(q / 4), floor(q / 5))
                    add(low, p, at, low.duration)
                end
            elseif r == 23 then
                add(high, step(high, -1), at - floor(q / 8), floor(q / 8))
            elseif r == 24 and high.duration >= 4 then
                local grace, pitch = min(floor(q / 12), floor(high.duration / 4)), step(high, 1)
                if pitch then
                    add(high, pitch, at + grace, grace)
                    add(high, high.pitch, at + grace * 2, high.duration - grace * 2)
                    high.duration = grace
                end
            elseif r == 25 and b == last and high.duration >= 4 and step(high, 3) then
                local unit = floor(high.duration / 4)
                for k = 1, 3 do
                    add(high, step(high, k), at + k * unit, k == 3 and high.duration - 3 * unit or unit)
                end
                high.duration = unit
            elseif r == 26 then
                for k = 1, 2 do
                    local start = at + high.duration + k * floor(q / 4)
                    add(high, high.pitch, start, min(floor(q / 8), next_at - start))
                end
            else
                for i = a, b do
                    local n, pos = notes[i], i - a
                    if rolls[r] then roll(n, rolls[r])
                    elseif r == 21 then
                        add(n, n.pitch, at - floor(q / 24), floor(q / 32))
                    elseif r == 22 and n.duration >= 8 then
                        local size = floor(n.duration / 5)
                        add(n, n.pitch, at + floor(n.duration * 5 / 8), size)
                        n.duration = size
                    elseif (r == 27 or r == 28) and count > 1 then
                        local rank = r == 27 and pos or count - 1 - pos
                        local delay = rank * min(floor(q / 32), floor(span / (count + 1)))
                        n.start, n.duration = at + delay, n.duration - delay
                    elseif (r == 29 or r == 30) and count > 1 and span >= count then
                        local rank = pos
                        if r == 30 then rank = min(pos * 2, (count - 1 - pos) * 2 + 1) end
                        local unit = span / count
                        n.start = at + floor(unit * rank)
                        n.duration = max(1, floor(unit * 0.85))
                    elseif r == 31 and pos > 0 and span >= 2 then
                        local delay = min(floor(q / 2), floor(span / 2))
                        n.start, n.duration = at + delay, min(delay, floor(q / 4))
                    elseif r >= 32 then
                        express(n, r, time, at / q, attack, pos, count)
                    end
                end
            end
            attack, a = attack + 1, b + 1
        end
        first = last + 1
    end
    commit_additions(ctx, planned)
end

-- Stable argument, then title/description pairs in EN, ES, FR, PT, JA and ZH.
local function preset(id, group, number, en, es, fr, pt, ja, zh)
    return { id = id, group = group, name = en[1], description = en[2],
        arguments = {number}, translations = { es = es, fr = fr, pt = pt, ja = ja, zh = zh } }
end
return {
    api_version = 1,
    id = "hay.midi.musical_recipes",
    name = "Musical recipes",
    description = "Apply a numbered MIDI recipe to the selection or the whole clip. Browse named recipes in the Explorer.",
    parameters = {{
        key = "recipe", label = "Recipe", kind = "number", whole = true,
        default = 1, min = 1, max = 40, step = 1,
        hint = "1–12 harmony, 13–31 rhythm, 32–40 expression",
    }},
    presets = {
        preset("third_above", "harmony", "1", {"Third above", "Harmonize the top voice in thirds."}, {"Tercera arriba", "Armoniza la voz superior en terceras."},
            {"Tierce au-dessus", "Harmonise la voix aiguë à la tierce supérieure."}, {"Terça acima", "Harmonize a voz mais aguda em terças acima."}, {"3度上のハモり", "最高音の3度上にハーモニーを加えます。"}, {"上方三度", "在最高声部上方叠加三度和声。"}),
        preset("third_below", "harmony", "2", {"Third below", "Add a lower harmony under the bottom voice."}, {"Tercera abajo", "Añade una tercera bajo la voz más grave."},
            {"Tierce en dessous", "Ajoute une tierce sous la voix la plus grave."}, {"Terça abaixo", "Acrescente uma terça abaixo da voz mais grave."}, {"3度下のハモり", "最低音の3度下にハーモニーを加えます。"}, {"下方三度", "在最低声部下方叠加三度和声。"}),
        preset("high_sixth", "harmony", "3", {"High sixth", "Float a sixth above the melody."}, {"Sexta arriba", "Dobla la melodía a una sexta por encima."},
            {"Sixte au-dessus", "Double la mélodie à la sixte supérieure."}, {"Sexta acima", "Dobre a melodia uma sexta acima."}, {"6度上のハモり", "メロディーに6度上の音を重ねます。"}, {"高六度", "在旋律上方六度叠加一条声部。"}),
        preset("sub_double", "harmony", "4", {"Sub double", "Double the lowest note one octave down."}, {"Doble de subgrave", "Dobla la nota más grave una octava abajo."},
            {"Doublure de basse", "Double la note la plus grave à l’octave inférieure."}, {"Dobra de subgrave", "Dobre a nota mais grave uma oitava abaixo."}, {"サブベース", "最低音の1オクターブ下に音を重ねます。"}, {"低八度加厚", "在最低音下方叠加一个八度。"}),
        preset("octave_shimmer", "harmony", "5", {"Octave shimmer", "Bring in the high octave a little late."}, {"Brillo de octava", "La octava aguda entra con un leve retraso."},
            {"Éclat d’octave", "Fais entrer l’octave aiguë avec un léger retard."}, {"Brilho de oitava", "Atrase um pouco a entrada da oitava aguda."}, {"オクターブの輝き", "1オクターブ上の音を少し遅らせて重ねます。"}, {"八度微光", "让高八度的音符稍晚进入。"}),
        preset("power_stack", "harmony", "6", {"Power stack", "Build an open fifth and octave from the bass."}, {"Quinta y octava", "Añade quinta y octava desde el bajo."},
            {"Quinte et octave", "Ajoute une quinte et une octave au-dessus de la basse."}, {"Quinta e oitava", "Acrescente uma quinta e uma oitava acima do baixo."}, {"5度とオクターブ", "ベースの5度上と1オクターブ上に音を加えます。"}, {"强力和弦", "在低音上方叠加五度和八度。"}),
        preset("open_ninth", "harmony", "7", {"Open ninth", "Add a third and a high ninth above the bass."}, {"Novena abierta", "Suma tercera y novena abierta sobre el bajo."},
            {"Neuvième ouverte", "Ajoute une tierce et une neuvième au-dessus de la basse."}, {"Nona aberta", "Acrescente uma terça e uma nona acima do baixo."}, {"開放的な9度", "ベースの3度上と9度上に音を加えます。"}, {"开放九度", "在低音上方加入三度和高九度。"}),
        preset("stacked_fourths", "harmony", "8", {"Stacked fourths", "Stack two scale fourths for a suspended color."}, {"Cuartas apiladas", "Superpón dos cuartas para dar un aire suspendido."},
            {"Quartes superposées", "Empile deux quartes pour une couleur suspendue."}, {"Quartas sobrepostas", "Sobreponha duas quartas para dar um ar suspenso."}, {"4度堆積", "4度を2つ重ねて浮遊感を出します。"}, {"四度叠置", "连续叠加两个调内四度，营造悬浮感。"}),
        preset("jazz_shells", "harmony", "9", {"Jazz shells", "Voice just the third and seventh over the bass."}, {"Guía de jazz", "Añade solo tercera y séptima sobre el bajo."},
            {"Voicing jazz", "Ajoute seulement la tierce et la septième sur la basse."}, {"Vozes-guia de jazz", "Acrescente só a terça e a sétima sobre o baixo."}, {"ジャズのガイドトーン", "ベースに3度と7度の音だけを加えます。"}, {"爵士骨架", "在低音上方只保留三音和七音。"}),
        preset("tresillo_bass", "harmony", "10", {"Tresillo bass", "Add a 3+3+2 bass figure under each held chord."}, {"Bajo de tresillo", "Crea un bajo 3+3+2 debajo de cada acorde largo."},
            {"Basse en tresillo", "Place une basse en 3+3+2 sous chaque accord tenu."}, {"Baixo em tresillo", "Toque um baixo em 3+3+2 sob cada acorde sustentado."}, {"トレシージョベース", "伸ばしたコードの下に3+3+2のベースを加えます。"}, {"三三二低音", "在每个长和弦下方加入 3+3+2 的低音节奏。"}),
        preset("low_answer", "harmony", "11", {"Low answer", "Answer the melody a sixth below after a dotted eighth."}, {"Respuesta grave", "Responde una sexta abajo tras una corchea con puntillo."},
            {"Réponse grave", "Après une croche pointée, réponds une sixte plus bas."}, {"Resposta grave", "Após uma colcheia pontuada, responda uma sexta abaixo."}, {"低音の応答", "付点8分音符の長さだけ遅れて6度下の音で応えます。"}, {"低音回应", "延迟一个附点八分音符，在低六度处回应旋律。"}),
        preset("bass_pickup", "harmony", "12", {"Bass pickup", "Lead into the low octave from a scale step below."}, {"Entrada al bajo", "Entra en la octava grave desde el grado inferior."},
            {"Levée de basse", "Aborde l’octave grave par le degré inférieur."}, {"Anacruse de baixo", "Chegue à oitava grave pelo grau logo abaixo."}, {"ベースの導入音", "音階の1音下から低いオクターブの音へつなぎます。"}, {"低音引入", "从下方相邻的音阶音引入低八度。"}),
        preset("late_double", "rhythm", "13", {"Late double", "Retrigger each note at the last third."}, {"Doble tardío", "Repite el ataque al entrar en el último tercio."},
            {"Reprise tardive", "Répète l’attaque au début du dernier tiers de la note."}, {"Repetição tardia", "Repita o ataque no início do último terço de cada nota."}, {"後ろ寄りの連打", "各音の最後の3分の1に入るところでもう一度鳴らします。"}, {"延后双击", "在每个音符的最后三分之一处再次触发。"}),
        preset("triplet_roll", "rhythm", "14", {"Triplet roll", "Fit three even hits inside each note."}, {"Redoble de tres", "Reparte tres golpes iguales dentro de cada nota."},
            {"Roulement en triolet", "Divise chaque note en trois frappes égales."}, {"Rufo em tercina", "Divida cada nota em três batidas iguais."}, {"3連ロール", "各音を均等な3連打に分けます。"}, {"三连击", "将每个音符均分为三次敲击。"}),
        preset("speed_ramp", "rhythm", "15", {"Speed ramp", "Halve the gap between hits toward the end."}, {"Redoble acelerado", "Reduce a la mitad los intervalos al final."},
            {"Roulement accéléré", "Divise par deux l’écart entre les frappes à la fin."}, {"Rufo acelerado", "Reduza pela metade o intervalo entre as batidas no final."}, {"加速ロール", "終わりに向けて連打の間隔を半分ずつに縮めます。"}, {"渐快连击", "逐渐缩短击打间隔，结束时减至一半。"}),
        preset("tape_brake", "rhythm", "16", {"Tape brake", "Start with a burst and stretch out each repeat."}, {"Freno de cinta", "Empieza con una ráfaga y espacia los golpes."},
            {"Freinage de bande", "Commence par une rafale puis espace les frappes."}, {"Freio de fita", "Comece com uma rajada e afaste as batidas aos poucos."}, {"テープブレーキ", "細かな連打から徐々に間隔を広げます。"}, {"磁带刹停", "从密集连击开始，逐渐拉长重复间隔。"}),
        preset("dembow", "rhythm", "17", {"Dembow hits", "Turn each long note into a 3+1+2+2 rhythm."}, {"Golpes de dembow", "Reparte cada nota larga en un patrón 3+1+2+2."},
            {"Rythme dembow", "Découpe chaque note longue en 3+1+2+2."}, {"Batida de dembow", "Divida cada nota longa em 3+1+2+2."}, {"デンボウのリズム", "長い音を3+1+2+2のリズムに分けます。"}, {"Dembow 鼓点", "将每个长音转为 3+1+2+2 的节奏。"}),
        preset("son_clave", "rhythm", "18", {"Son clave", "Fit a 3–2 son clave inside each held note."}, {"Clave de son", "Traza una clave de son 3–2 en cada nota larga."},
            {"Clave de son", "Place une clave de son 3–2 dans chaque note tenue."}, {"Clave de son", "Encaixe uma clave de son 3–2 em cada nota sustentada."}, {"ソン・クラーベ", "伸ばした音を3–2のソン・クラーベに刻みます。"}, {"Son 克拉维", "在每个长音中加入 3–2 型 Son 克拉维节奏。"}),
        preset("drill_fill", "rhythm", "19", {"Drill fill", "Cross a 12-part pulse and close with a triplet."}, {"Remate drill", "Cruza doce pulsos y cierra con un tresillo."},
            {"Relance drill", "Joue sur douze subdivisions et termine en triolet."}, {"Virada de drill", "Use doze subdivisões e feche com uma tercina."}, {"ドリルのフィル", "12分割のリズムを3連打で締めます。"}, {"Drill 加花", "在十二等分的脉冲上交错打点，以三连音收尾。"}),
        preset("trap_hats", "rhythm", "20", {"Trap hats", "Double the hit rate in the last quarter of each note."}, {"Hi-hats trap", "Duplica la velocidad en el último cuarto de la nota."},
            {"Charleston trap", "Double la cadence dans le dernier quart de chaque note."}, {"Chimbal de trap", "Dobre a velocidade no último quarto de cada nota."}, {"トラップハット", "各音の最後の4分の1だけ刻みを倍にします。"}, {"Trap 踩镲", "在每个音符的最后四分之一将击打速度加倍。"}),
        preset("snare_flam", "rhythm", "21", {"Snare flam", "Add a tight grace hit just before the main hit."}, {"Flam de caja", "Pon un golpe corto justo antes del principal."},
            {"Fla de caisse claire", "Glisse une frappe brève juste avant la principale."}, {"Flam de caixa", "Toque uma batida curta logo antes da principal."}, {"スネアのフラム", "メインの打音の直前に短い打音を加えます。"}, {"军鼓复倚击", "在主击之前紧贴着加一次轻击。"}),
        preset("funk_chops", "rhythm", "22", {"Funk chops", "Cut each note into two short, off-center stabs."}, {"Cortes funk", "Convierte cada nota en dos golpes secos y sincopados."},
            {"Accents funk", "Découpe chaque note en deux frappes sèches et syncopées."}, {"Cortes de funk", "Transforme cada nota em dois ataques secos e sincopados."}, {"ファンクの刻み", "各音をシンコペーションの効いた短い2打に分けます。"}, {"放克切分", "将每个音符切成两个偏离正拍的短音。"}),
        preset("grace_below", "rhythm", "23", {"Grace from below", "Approach the high voice from one scale step below."}, {"Adorno inferior", "Anticipa la voz aguda desde el grado inferior."},
            {"Appoggiature grave", "Prépare la voix aiguë par le degré inférieur."}, {"Ornamento inferior", "Prepare a voz aguda com o grau logo abaixo."}, {"下からの前打音", "最高音の直前に音階で1つ下の音を加えます。"}, {"下方倚音", "从下方相邻的音阶音引向高声部。"}),
        preset("upper_mordent", "rhythm", "24", {"Upper mordent", "Touch the next scale note and return to the melody."}, {"Mordente superior", "Roza el grado superior y vuelve a la melodía."},
            {"Mordant supérieur", "Effleure le degré supérieur et reviens à la mélodie."}, {"Mordente superior", "Passe pelo grau acima e volte à melodia."}, {"上方モルデント", "音階で1つ上の音に触れて元の音に戻ります。"}, {"上波音", "快速触及上方相邻的音阶音，再回到旋律音。"}),
        preset("rising_exit", "rhythm", "25", {"Rising exit", "Turn the last high note into a four-note climb."}, {"Remate ascendente", "La última nota aguda sube en cuatro pasos."},
            {"Finale ascendante", "Transforme la dernière note aiguë en montée de quatre notes."}, {"Final ascendente", "Transforme a última nota aguda numa subida de quatro notas."}, {"駆け上がる締め", "最後の最高音を4音の上昇フレーズに変えます。"}, {"上行收尾", "将最后一个高音变成四个上行音符。"}),
        preset("gap_echo", "rhythm", "26", {"Echo in the gaps", "Fit up to two short replies in gaps after the melody."}, {"Eco en los huecos", "Añade hasta dos respuestas si hay sitio entre las notas."},
            {"Écho dans les silences", "Glisse deux brèves réponses dans les silences de la mélodie."}, {"Eco nas pausas", "Encaixe duas respostas curtas nas pausas da melodia."}, {"隙間のエコー", "メロディーの休符に短い応答を2音入れます。"}, {"间隙回声", "在旋律之后的空隙中加入最多两次简短回应。"}),
        preset("strum_up", "rhythm", "27", {"Low-to-high strum", "Spread the chord from bass to treble, with a shared end."}, {"Rasgueo ascendente", "Escalona las entradas de grave a agudo sin mover el final."},
            {"Balayage ascendant", "Égrène l’accord du grave à l’aigu sans déplacer la fin des notes."}, {"Do grave ao agudo", "Escalone as entradas do grave ao agudo sem mover o fim das notas."}, {"低音からのストラム", "音の終わりを保ち、低音から高音へ順に鳴らします。"}, {"低到高扫弦", "从低到高依次奏响和弦，各音同时结束。"}),
        preset("strum_down", "rhythm", "28", {"High-to-low strum", "Spread the chord from treble to bass."}, {"Rasgueo descendente", "Escalona el acorde de agudo a grave."},
            {"Balayage descendant", "Égrène l’accord de l’aigu au grave."}, {"Do agudo ao grave", "Escalone as entradas do acorde do agudo ao grave."}, {"高音からのストラム", "高音から低音へ順にコードを鳴らします。"}, {"高到低扫弦", "从高到低依次奏响和弦。"}),
        preset("climbing_arp", "rhythm", "29", {"Climbing arp", "Divide each chord into short ascending steps."}, {"Arpegio ascendente", "Reparte el acorde en notas cortas ascendentes."},
            {"Arpège ascendant", "Joue l’accord en notes courtes du grave à l’aigu."}, {"Arpejo ascendente", "Toque o acorde em notas curtas do grave ao agudo."}, {"上昇アルペジオ", "コードを低音から順に短い音で鳴らします。"}, {"上行琶音", "将每个和弦分解为短促的上行音符。"}),
        preset("outside_in_arp", "rhythm", "30", {"Outside-in arp", "Alternate low and high voices toward the center."}, {"Arpegio de extremos", "Alterna voces graves y agudas hacia el centro."},
            {"Arpège vers le centre", "Alterne graves et aigus en allant vers le centre de l’accord."}, {"Arpejo para o centro", "Alterne graves e agudos até chegar ao centro do acorde."}, {"外から内へ", "低音と高音を交互に鳴らしながらコードの中央へ進みます。"}, {"向内琶音", "高低声部交替弹奏，逐渐向中间靠拢。"}),
        preset("bass_skank", "rhythm", "31", {"Bass and skank", "Hold the bass and put the upper chord on the offbeat."}, {"Bajo y contratiempo", "Sostén el bajo y recorta el acorde a contratiempo."},
            {"Basse et contretemps", "Tiens la basse et joue les voix du haut à contretemps."}, {"Baixo e contratempo", "Sustente o baixo e toque as vozes agudas no contratempo."}, {"ベースと裏打ち", "ベースを伸ばし、上の声部を裏拍で短く鳴らします。"}, {"低音与反拍", "保持低音，在反拍奏响上方的和弦。"}),
        preset("crescendo", "expression", "32", {"Build momentum", "Grow from a soft opening to an accented ending."}, {"Crescendo", "Sube de una entrada suave a un cierre acentuado."},
            {"Crescendo", "Commence en douceur et accentue la fin de la phrase."}, {"Crescendo", "Comece suave e termine a frase com um acento."}, {"クレッシェンド", "柔らかく始め、フレーズの終わりを強調します。"}, {"渐强", "从柔和的开头逐渐增强，以重音结束。"}),
        preset("diminuendo", "expression", "33", {"Fade the phrase", "Lean into the opening and ease off toward the end."}, {"Diminuendo", "Apoya la entrada y suelta la frase hacia el final."},
            {"Diminuendo", "Marque le début et allège la fin de la phrase."}, {"Diminuendo", "Dê peso ao início e suavize a frase no final."}, {"ディミヌエンド", "出だしを強め、終わりに向けて力を抜きます。"}, {"渐弱", "突出开头，逐渐减弱至乐句结束。"}),
        preset("phrase_arc", "expression", "34", {"Phrase arc", "Swell in the middle and relax at both ends."}, {"Arco de frase", "Da fuerza al centro y relaja los extremos."},
            {"Arche mélodique", "Renforce le milieu de la phrase et adoucis les extrémités."}, {"Arco da frase", "Dê força ao meio da frase e suavize as pontas."}, {"フレーズの山", "フレーズの中央を強め、両端を柔らかくします。"}, {"乐句弧线", "中段加强，两端放松。"}),
        preset("backbeat", "expression", "35", {"Backbeat", "Emphasize beats two and four in a four-beat pulse."}, {"Acento de caja", "Acentúa el dos y el cuatro en un pulso de cuatro tiempos."},
            {"Backbeat", "Accentue les temps deux et quatre en mesure à quatre temps."}, {"Backbeat", "Acentue o segundo e o quarto tempos em compasso quaternário."}, {"バックビート", "4拍子の2拍目と4拍目を強調します。"}, {"反拍重音", "突出四拍中的第二拍和第四拍。"}),
        preset("alternating_hats", "expression", "36", {"Alternating hats", "Soften every other attack like two alternating hands."}, {"Hi-hats alternos", "Suaviza un ataque de cada dos como al alternar las manos."},
            {"Charleston alterné", "Adoucis une attaque sur deux, comme en alternant les mains."}, {"Chimbal alternado", "Suavize um ataque a cada dois, como ao alternar as mãos."}, {"交互に刻むハット", "左右の手で交互に叩くように1打おきに弱めます。"}, {"交替踩镲", "每隔一次击打就减弱力度，模拟双手交替。"}),
        preset("tresillo_accents", "expression", "37", {"3+3+2 accents", "Highlight a repeating 3+3+2 pattern across eighth notes."}, {"Acentos 3+3+2", "Marca el patrón 3+3+2 sobre las corcheas."},
            {"Accents 3+3+2", "Accentue les croches selon le motif 3+3+2."}, {"Acentos 3+3+2", "Marque o padrão 3+3+2 nas colcheias."}, {"3+3+2のアクセント", "8分音符に3+3+2のアクセントを付けます。"}, {"三三二重音", "在八分音符上突出循环的 3+3+2 重音。"}),
        preset("melody_forward", "expression", "38", {"Melody forward", "Lift the highest chord tone and soften the rest."}, {"Melodía al frente", "Destaca la nota superior y suaviza las demás."},
            {"Mélodie en avant", "Fais ressortir la note aiguë de l’accord et adoucis les autres."}, {"Melodia em destaque", "Realce a nota mais aguda do acorde e suavize as outras."}, {"メロディーを前に", "コードの最高音を際立たせ、他の音を抑えます。"}, {"突出旋律", "加强和弦最高音，减弱其余音符。"}),
        preset("bass_anchor", "expression", "39", {"Anchor the bass", "Emphasize the lowest voice and ease back the high notes."}, {"Peso en el bajo", "Refuerza la voz grave y suaviza las agudas."},
            {"Assise de basse", "Renforce la voix grave et allège les voix aiguës."}, {"Peso no baixo", "Reforce a voz grave e suavize as agudas."}, {"ベースを強調", "最低音を強め、上の声部を抑えます。"}, {"稳固低音", "突出最低声部，减弱高音。"}),
        preset("stereo_seating", "expression", "40", {"Stereo seating", "Spread chords left to right with per-note pan support."}, {"Apertura estéreo", "Abre cada acorde si el instrumento admite paneo por nota."},
            {"Ouverture stéréo", "Place les graves à gauche et les aigus à droite dans chaque accord."}, {"Abertura estéreo", "Em cada acorde, coloque os graves à esquerda e os agudos à direita."}, {"ステレオの広がり", "コードごとに低音を左へ、高音を右へ振り分けます。"}, {"立体声布局", "在支持逐音符声像的乐器上，将和弦音从左到右铺开。"}),
    },
    run = run,
}
