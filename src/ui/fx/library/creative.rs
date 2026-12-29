//! Serial inserts. Store only deliberate changes to each device's controls.
//! Resolve the Lua keys at load time, not while the Explorer scans or paints.
use super::{FxChain, LuaComponents, Preset, Source, device};
use crate::ui::i18n::Language;

type Stage = (&'static str, &'static [(&'static str, f32)]);

pub(super) struct Rack {
    pub(super) titles: [&'static str; Language::ALL.len()],
    path: &'static str,
    stages: &'static [Stage],
}

pub(super) fn entries(lang: Language) -> impl Iterator<Item = Preset> {
    let title = match lang {
        Language::Es => 0,
        Language::En => 1,
        Language::Fr => 2,
        Language::Pt => 3,
        Language::Ja => 4,
        Language::Zh => 5,
    };
    RACKS.iter().map(move |rack| Preset {
        name: rack.titles[title].into(),
        category: rack.path.into(),
        source: Source::Creative(rack),
    })
}

impl Rack {
    pub(super) fn build(&self, bank: &LuaComponents) -> Result<FxChain, String> {
        let mut nodes = Vec::with_capacity(self.stages.len());
        for &(id, controls) in self.stages {
            let desc = bank
                .registry
                .get(id)
                .ok_or_else(|| format!("Missing component {id}"))?;
            let mut params = Vec::with_capacity(controls.len());
            for &(key, value) in controls {
                let c = desc
                    .controls
                    .iter()
                    .find(|c| c.key == key)
                    .ok_or_else(|| format!("Missing control {id}.{key}"))?;
                params.push((c.id, value));
            }
            nodes.push(device(bank, id, &params)?);
        }
        FxChain::restore(nodes)
    }
}

// Keep each signal path readable as a strip of devices. Time-based inserts
// are intentionally subtle on vocals and drums. Echo divisions use project tempo.
#[rustfmt::skip]
const RACKS: &[Rack] = &[
    Rack {
        titles: ["Voz al frente", "Upfront vocal", "Voix au premier plan", "Voz em destaque", "前に出るボーカル", "突出人声"],
        path: "HP → Opto → Air",
        stages: &[
            ("hay.fx.filter", &[("mode", 1.), ("cutoff", 82.)]),
            ("hay.fx.compressor", &[("mode", 2.), ("threshold", -21.), ("ratio", 2.5), ("attack", 14.), ("release", 105.), ("knee", 8.), ("range", 6.), ("mix", 77.)]),
            ("hay.fx.filter", &[("mode", 6.), ("cutoff", 8200.), ("gain", 1.2)]),
        ],
    },
    Rack {
        titles: ["Dobles abiertos", "Wide doubles", "Doublages larges", "Dobras abertas", "広がるダブル", "加宽叠唱"],
        path: "HP → Ensemble → Slap",
        stages: &[
            ("hay.fx.filter", &[("mode", 1.), ("cutoff", 155.)]),
            ("hay.fx.lab440_ensemble", &[("mix", 42.), ("speed", 0.37)]),
            ("hay.fx.echo", &[("time_l", 21.), ("time_r", 32.), ("feedback", 0.), ("hp", 200.), ("lp", 7600.), ("mix", 18.), ("drive", 0.), ("wobble", 4.)]),
        ],
    },
    Rack {
        titles: ["Ad-libs de trap", "Trap ad-libs", "Ad-libs trap", "Ad-libs de trap", "トラップの合いの手", "Trap即兴人声"],
        path: "HP → Ping Pong → Reverb",
        stages: &[
            ("hay.fx.filter", &[("mode", 1.), ("cutoff", 245.)]),
            ("hay.fx.echo", &[("mode", 1.), ("sync", 1.), ("div_l", 2.), ("div_r", 3.), ("feedback", 32.), ("hp", 365.), ("lp", 5100.), ("mix", 24.)]),
            ("hay.fx.reverb", &[("predelay", 36.), ("decay", 2.8), ("low_cut", 300.), ("mix", 14.)]),
        ],
    },
    Rack {
        titles: ["Aire de piano", "Piano air", "Piano aérien", "Piano arejado", "ピアノの空気感", "空灵钢琴"],
        path: "High Shelf → Reverb",
        stages: &[
            ("hay.fx.filter", &[("mode", 6.), ("cutoff", 5800.), ("gain", 1.5)]),
            ("hay.fx.reverb", &[("predelay", 25.), ("decay", 1.85), ("size", 61.), ("low_cut", 180.), ("high_cut", 11500.), ("damp", 28.), ("mix", 13.)]),
        ],
    },
    Rack {
        titles: ["Bajo con peso", "Weighted bass", "Basse profonde", "Baixo encorpado", "太いベース", "厚重贝斯"],
        path: "Low Shelf → Tape → Bass Mono",
        stages: &[
            ("hay.fx.filter", &[("mode", 5.), ("cutoff", 105.), ("gain", 1.8)]),
            ("hay.fx.saturator", &[("mode", 1.), ("drive", 4.), ("tone", -12.), ("output", -4.), ("mix", 30.)]),
            ("hay.fx.utility_pro", &[("bass_mono", 1.), ("bass_freq", 125.), ("gain", -1.5)]),
        ],
    },
    Rack {
        titles: ["808 con filo", "808 edge", "808 incisive", "808 com ataque", "エッジの効いた808", "锐利808"],
        path: "Transient → Saturator → Bass Mono",
        stages: &[
            ("hay.fx.transient", &[("attack", 14.), ("speed", 63.), ("output", -1.5), ("mix", 54.)]),
            ("hay.fx.saturator", &[("mode", 2.), ("drive", 9.), ("tone", 16.), ("output", -7.), ("mix", 23.)]),
            ("hay.fx.utility_pro", &[("bass_mono", 1.), ("bass_freq", 145.)]),
        ],
    },
    Rack {
        titles: ["Pegada de batería", "Drum punch", "Batterie percutante", "Bateria com impacto", "ドラムのパンチ", "强劲鼓组"],
        path: "Transient → Punch Comp",
        stages: &[
            ("hay.fx.transient", &[("attack", 21.), ("sustain", -11.), ("speed", 55.), ("sc_hp", 55.), ("output", -2.), ("mix", 65.)]),
            ("hay.fx.compressor", &[("mode", 3.), ("threshold", -17.), ("ratio", 3.), ("attack", 28.), ("release", 94.), ("sc_hp", 75.), ("mix", 60.)]),
        ],
    },
    Rack {
        titles: ["Caja en sala", "Snare room", "Caisse claire en salle", "Caixa na sala", "スネアのルーム感", "军鼓房间感"],
        path: "Transient → Room",
        stages: &[
            ("hay.fx.transient", &[("attack", 12.), ("sustain", -23.), ("speed", 75.), ("output", -1.), ("mix", 61.)]),
            ("hay.fx.reverb", &[("predelay", 9.), ("decay", 0.62), ("size", 34.), ("low_cut", 220.), ("high_cut", 7100.), ("mix", 17.)]),
        ],
    },
    Rack {
        titles: ["Hi-hats de trap", "Trap hats", "Charleston trap", "Chimbal de trap", "トラップハット", "Trap踩镲"],
        path: "HP → Transient → 1/8T",
        stages: &[
            ("hay.fx.filter", &[("mode", 1.), ("cutoff", 510.)]),
            ("hay.fx.transient", &[("attack", 9.), ("sustain", -32.), ("speed", 84.), ("output", -1.), ("mix", 69.)]),
            ("hay.fx.echo", &[("mode", 1.), ("sync", 1.), ("div_l", 1.), ("div_r", 1.), ("feedback", 14.), ("hp", 1700.), ("lp", 9400.), ("mix", 11.)]),
        ],
    },
    Rack {
        titles: ["Guitarra de reggaetón", "Reggaeton guitar", "Guitare reggaeton", "Guitarra de reggaeton", "レゲトンギター", "雷鬼顿吉他"],
        path: "HP → Chorus → 1/8.",
        stages: &[
            ("hay.fx.filter", &[("mode", 1.), ("cutoff", 115.)]),
            ("hay.fx.modulation", &[("mode", 0.), ("rate_hz", 0.7), ("depth", 28.), ("feedback", 6.), ("stereo", 130.), ("mix", 21.)]),
            ("hay.fx.echo", &[("sync", 1.), ("div_l", 3.), ("div_r", 2.), ("feedback", 23.), ("hp", 270.), ("lp", 5400.), ("mix", 16.)]),
        ],
    },
    Rack {
        titles: ["Eco de dub", "Dub echoes", "Échos dub", "Ecos de dub", "ダブエコー", "Dub回声"],
        path: "Tape → Ping Pong → Reverb",
        stages: &[
            ("hay.fx.saturator", &[("mode", 1.), ("drive", 5.), ("output", -4.5), ("mix", 35.)]),
            ("hay.fx.echo", &[("mode", 1.), ("sync", 1.), ("div_l", 3.), ("div_r", 5.), ("feedback", 51.), ("hp", 260.), ("lp", 3600.), ("wobble", 24.), ("mix", 25.)]),
            ("hay.fx.reverb", &[("predelay", 8.), ("decay", 1.4), ("size", 40.), ("low_cut", 300.), ("high_cut", 5200.), ("mix", 12.)]),
        ],
    },
    Rack {
        titles: ["Transición filtrada", "Filter sweep", "Transition filtrée", "Transição filtrada", "フィルターのうねり", "滤波扫频"],
        path: "Auto Filter → 1/4 → Reverb",
        stages: &[
            ("hay.fx.lab440_auto_filter", &[("cutoff", 490.), ("resonance", 27.), ("sweep", 3.5), ("attack", 24.), ("release", 320.), ("mix", 75.)]),
            ("hay.fx.echo", &[("sync", 1.), ("div_l", 5.), ("div_r", 5.), ("feedback", 26.), ("mix", 18.)]),
            ("hay.fx.reverb", &[("decay", 3.5), ("low_cut", 255.), ("mix", 21.)]),
        ],
    },
    Rack {
        titles: ["Voz de teléfono", "Telephone vocal", "Voix au téléphone", "Voz de telefone", "電話風ボーカル", "电话人声"],
        path: "HP → LP → Saturator",
        stages: &[
            ("hay.fx.filter", &[("mode", 1.), ("cutoff", 420.)]),
            ("hay.fx.filter", &[("mode", 0.), ("cutoff", 3250.)]),
            ("hay.fx.saturator", &[("mode", 2.), ("drive", 7.), ("output", -5.), ("mix", 36.)]),
        ],
    },
    Rack {
        titles: ["Teclas lo-fi", "Lo-fi keys", "Clavier lo-fi", "Teclas lo-fi", "Lo-fi キー", "Lo-fi键盘"],
        path: "Bitcrush → LP → Chorus",
        stages: &[
            ("hay.fx.saturator", &[("mode", 4.), ("drive", 8.), ("tone", -18.), ("output", -6.), ("mix", 22.)]),
            ("hay.fx.filter", &[("mode", 0.), ("cutoff", 4600.)]),
            ("hay.fx.modulation", &[("mode", 0.), ("rate_hz", 0.28), ("depth", 41.), ("feedback", 4.), ("mix", 28.)]),
        ],
    },
    Rack {
        titles: ["Estela inversa", "Reverse trail", "Traînée inversée", "Rastro reverso", "逆再生の余韻", "反向余音"],
        path: "Grain Reverse → Hall",
        stages: &[
            ("hay.fx.grain_reverse", &[("sync", 2.), ("size", 185.), ("position", 40.), ("spray", 26.), ("spread", 62.), ("mix", 33.)]),
            ("hay.fx.reverb", &[("predelay", 28.), ("decay", 4.2), ("size", 85.), ("low_cut", 200.), ("mix", 24.)]),
        ],
    },
    Rack {
        titles: ["Pad de cristal", "Glass pad", "Nappe de verre", "Pad de cristal", "ガラスのパッド", "水晶铺底"],
        path: "Grain Harmony → Hall → Pump",
        stages: &[
            ("hay.fx.grain_harmony", &[("interval", 12.), ("size", 145.), ("rate", 20.), ("spread", 75.), ("mix", 21.)]),
            ("hay.fx.reverb", &[("decay", 4.8), ("size", 91.), ("high_cut", 8800.), ("low_cut", 250.), ("mix", 29.)]),
            ("hay.fx.shaper", &[("shape", 0.), ("rate", 2.), ("depth", 27.), ("mix", 66.)]),
        ],
    },
];

#[cfg(test)]
mod tests {
    use super::super::factory;
    use super::*;
    use crate::audio::effects::compile_live;
    use crate::ui::project::effects::prepare_components;
    use std::collections::{BTreeMap, HashSet};

    #[test]
    fn creative_racks_are_distinct_in_each_language() {
        for lang in Language::ALL {
            let mut names = HashSet::new();
            for preset in entries(lang) {
                assert_eq!(preset.collection(), "creative");
                assert!(!preset.name.trim().is_empty());
                assert!(names.insert(preset.name), "{lang:?}");
            }
            assert_eq!(names.len(), 16);
        }
    }

    #[test]
    fn creative_racks_round_trip_and_process_stereo_in_the_live_engine() {
        let bank = LuaComponents::new();
        for rate in [44_100, 48_000] {
            // Bass, midrange and attack bursts followed by silence for the tails.
            let input: Vec<_> = (0..32_768)
                .map(|i| {
                    if i >= 24_576 {
                        return [0., 0.];
                    }
                    let phase = std::f32::consts::TAU * i as f32 / rate as f32;
                    let bass = 0.10 * (phase * 73.).sin();
                    let hit = 0.09 * (phase * 4300.).sin() * (-(i % 4096) as f32 / 180.).exp();
                    [bass + hit, bass + 0.08 * (phase * 660.).sin()]
                })
                .collect();
            for preset in entries(Language::En) {
                let name = &preset.name;
                let chain =
                    factory(&bank, &preset.source).unwrap_or_else(|e| panic!("{name}: {e}"));
                let bytes = elevate::project::encode_chain_preset(&chain).unwrap();
                let copy = elevate::project::decode_chain_preset(&bytes).unwrap();
                assert!(copy.nodes().len() >= 2 && copy.wiring().is_none(), "{name}");
                assert!(
                    copy.nodes()
                        .iter()
                        .map(|n| &n.kind)
                        .eq(chain.nodes().iter().map(|n| &n.kind)),
                    "{name}"
                );
                let instances = prepare_components(&[], &copy, &bank.registry, rate)
                    .unwrap_or_else(|e| panic!("{name}: {e}"));
                assert_eq!(instances.len(), copy.nodes().len(), "{name}");
                let (plan, _) =
                    compile_live(&copy, &BTreeMap::new(), &instances, &BTreeMap::new(), rate)
                        .unwrap();
                let mut out = input.clone();
                for chunk in out.chunks_mut(257) {
                    plan.process(chunk, rate);
                }
                assert!(out.iter().flatten().all(|x| x.is_finite()), "{name}");
                let peak = out.iter().flatten().fold(0_f32, |p, x| p.max(x.abs()));
                assert!(
                    (0.0001..1.).contains(&peak),
                    "{name} at {rate} Hz, peak {peak}"
                );
                assert!(
                    out.iter()
                        .flatten()
                        .zip(input.iter().flatten())
                        .any(|(a, b)| (a - b).abs() > 0.0001),
                    "Bypass: {name}"
                );
            }
        }
    }
}
