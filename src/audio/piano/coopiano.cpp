// Coopiano by Peter Cooper, MIT, github.com/peterc/coopiano @ bba9e06713552fadf33d93490526ae9c2ab66112.
// Jap adds shared strikes, concert voicing, una corda and virtual pickups.
#include "piano_host.hpp"
#include <atomic>
#include <future>

namespace {
// IDs are persisted in .loro and passed by Rust ChoppinPreset. Zero predates the bank.
enum Preset : uint8_t { Original = 0, GrandPiano = 1, Felt = 2, Vocal = 3, Pop = 4, Cinema = 5 };

// All variations of Grand use exactly the same hammer/string/tone coefficients.
// Only the soundboard, resonance, playing response and damper/knock options vary.
piano::Voicing grand_voicing() {
    piano::Voicing v;
    v.concert_grand = true;
    v.hammer.stiffness_scale = .74;
    v.hammer.mass_scale = 1.39;
    v.hammer.velocity_exponent = 1.1;
    v.hammer.maximum_velocity_mps = 4.25;
    v.hammer.felt_width_scale = 1.52;
    v.strings.treble_decay_scale = 0.8;
    v.strings.bridge_coupling = .93;
    v.strings.unison_detune_scale = 0.57;
    v.strings.treble_unison_detune = .45;
    v.strings.horizontal_ratio = .46;
    v.tone.fundamental_boost_db = 3.1;
    v.tone.mid_gain_db = -1.75;
    v.tone.mid_frequency_hz = 1450;
    v.resonance.gain = .26;
    return v;
}

// StrikeWorkspace must share the exact Key coefficients of its contact table.
struct Contacts {
    std::vector<piano::Key> keys;
    std::array<std::vector<piano::ContactResponse>, 88> strikes;
    explicit Contacts(const piano::Voicing& v) {
        for (int k=21; k<=108; ++k) keys.push_back(piano::make_key(k, v));
        std::atomic<int> next{0};
        auto prepare = [&] {
            for (int k; (k=next.fetch_add(1))<88;) {
                strikes[k].reserve(127);
                for (int v=1;v<=127;++v)
                    strikes[k].emplace_back(keys[k], std::max(.02, v/127.0));
            }
        };
        std::array<std::future<void>,3> workers;
        for (auto& worker:workers) worker=std::async(std::launch::async,prepare);
        prepare();
        for (auto& worker:workers) worker.get();
    }
};
const Contacts& contacts(Preset preset) {
    if (preset == Original) {
        static const Contacts original{piano::Voicing{}};
        return original;
    }
    static const Contacts grand{grand_voicing()};
    return grand;
}

struct Profile {
    instrument::Settings settings;
    double strike_limit = 1., curve = 1.;
    Profile(size_t voices, Preset preset) {
        auto& s = settings;
        s.maximum_voices = std::clamp<size_t>(voices,1,160);
        if (preset == Original) return;
        s.voicing = grand_voicing();
        s.voice_options.knock_gain = 0.67;
        auto& board = s.voicing.soundboard;
        auto& resonance = s.voicing.resonance;
        switch (preset) {
            case Felt:
                strike_limit = .74;
                curve = 1.08;
                board.treble_corner_hz = 1950;
                board.treble_slope = 2.55;
                board.spread = .54;
                s.voice_options.knock_gain = .31;
                s.voice_options.damper_scale = 1.23;
                resonance.gain = .32;
                s.gain *= 1.10;
                break;
            case Vocal:
                strike_limit = .91;
                curve = .98;
                board.bass_corner_hz = 145;
                board.treble_corner_hz = 2700;
                board.decay_scale = .8;
                board.spread = .83;
                s.voice_options.knock_gain = .48;
                s.voice_options.damper_scale = .78;
                resonance.gain = .13;
                s.gain *= 1.016;
                break;
            case Pop:
                curve = .80;
                board.bass_corner_hz = 115;
                board.treble_corner_hz = 5950;
                board.treble_slope = 1.35;
                board.decay_scale = .68;
                s.voice_options.knock_gain = 1.08;
                s.voice_options.damper_scale = .68;
                resonance.gain = .1;
                s.gain *= 1.13;
                break;
            case Cinema:
                curve = 1.17;
                board.treble_corner_hz = 3050;
                board.bass_corner_hz = 48;
                board.spread = 1.;
                board.position_depth = .82;
                board.decay_scale = 1.75;
                resonance.gain = .47;
                resonance.maximum_decay_seconds = 17.;
                resonance.damper_decay_seconds = .38;
                s.voice_options.knock_gain = .55;
                s.voice_options.damper_scale = 1.55;
                s.gain *= .96;
                break;
            default: break;
        }
    }
};
struct Grand {
    const Contacts& table;
    std::array<uint8_t,128> strike_index{};
    std::array<std::unique_ptr<piano::StrikeWorkspace>,88> work;
    instrument::Engine engine;
    piano_host::Adapter host;
    uint64_t seed = 1;
    unsigned quiet_frames = 0, rate;
    bool idle = true;
    int mic[2] = {64,64};
    std::array<double,16> una_corda{};
    int rpn_msb = 127, rpn_lsb = 127, range = 2, cents = 0;
    double bend = 0, mod = 0;
    void update_wheels() noexcept {
        engine.wheels(bend*(range+cents*0.01),mod*0.5,idle);
    }

    Grand(unsigned hz, Preset preset, const Profile& profile)
        : table(contacts(preset)), engine(profile.settings), host(engine), rate(hz) {
        // No power functions, allocation or table construction on note-on.
        for (int v=1; v<=127; ++v) {
            const double strike = 127. * profile.strike_limit * std::pow(v/127., profile.curve);
            strike_index[v] = static_cast<uint8_t>(std::clamp(std::lround(strike),1L,127L)-1);
        }
        for (size_t k=0;k<88;++k)
            work[k]=std::make_unique<piano::StrikeWorkspace>(table.keys[k], engine.settings().voice_options);
        host.prepare(rate,1024,0);
    }
};
}
extern "C" {
Grand* jap_grand_new(unsigned rate, size_t voices, uint8_t id) noexcept {
    if (id > Cinema || !piano_host::supported_rate(rate)) return nullptr;
    const auto preset = static_cast<Preset>(id);
    try { return new Grand(rate,preset,Profile(voices,preset)); } catch (...) { return nullptr; }
}
void jap_grand_delete(Grand* p) noexcept { delete p; }
void jap_grand_reset(Grand* p) noexcept { p->host.reset(); p->idle=true;
    p->una_corda = {};
    p->bend=p->mod=0; p->rpn_msb=p->rpn_lsb=127; p->seed=1; p->quiet_frames=0; }
void jap_grand_midi(Grand* p, uint8_t status,uint8_t key,uint8_t value) noexcept {
    const int ch=status&15;
    if (key>127 || value>127) return;
    switch (status&0xf0) {
        case 0x90:
            if (value) {
                const int index=std::clamp<int>(key,21,108)-21;
                auto& ws=*p->work[index];
                // The shifted hammer meets softer, less compacted felt. Pick
                // a gentler contact from the bank and lift one outer string.
                const double shift = p->una_corda[ch];
                const int strike = int(p->strike_index[value] * (1. - .17 * shift) + .5);
                if (ws.prepare(p->table.strikes[index][strike],p->seed++,shift) &&
                    p->engine.start_cached(ws.note(),key,ch)) {
                    p->quiet_frames=0;
                    p->idle=false;
                }
                return;
            }
            [[fallthrough]];
        case 0x80: p->engine.note_off(key,ch); break;
        case 0xe0: {
            const int raw = (int(value)<<7)+key-8192;
            p->bend = raw/(raw<0 ? 8192. : 8191.);
            p->update_wheels();
            break;
        }
        case 0xb0:
            switch (key) {
                case 1: p->mod = value/127.; p->update_wheels(); break;
                case 101: p->rpn_msb = value; break;
                case 100: p->rpn_lsb = value; break;
                case 99: case 98: p->rpn_msb=p->rpn_lsb=127; break;
                case 6: case 38:
                    if (!p->rpn_msb && !p->rpn_lsb) {
                        if (key == 6) p->range = std::min<int>(24,value);
                        else p->cents = std::min<int>(99,value);
                        p->update_wheels();
                    }
                    break;
                case 16: case 17:
                    p->mic[key-16] = value;
                    p->engine.position_mics(p->mic[0],p->mic[1],p->idle);
                    break;
                case 64: p->engine.pedal(ch,value/127.0); break;
                case 67: p->una_corda[ch] = value/127.0; break;
                case 91: p->engine.room_mix(value/127.0); break;
                case 120: jap_grand_reset(p); break;
                case 121:
                    p->una_corda[ch] = 0.;
                    p->bend=p->mod=0;
                    p->rpn_msb=p->rpn_lsb=127;
                    p->update_wheels();
                    p->engine.pedal(ch,false);
                    break;
                case 123: p->engine.all_notes_off(ch); break;
            }
    }
}
bool jap_grand_process(Grand* p,float* left,float* right,size_t n) noexcept {
    if (p->idle) {
        std::fill_n(left,n,0.f); std::fill_n(right,n,0.f);
        return true;
    }
    try {
        if (!p->host.process(left,right,n)) return false;
        // Don't run the convolution on an empty track. Preserve pedal position
        // and wait for a full second below -120 dB after the last voice.
        if (p->engine.active_voices()==0) {
            for (size_t i=0;i<n;++i) {
                if (std::max(std::abs(left[i]),std::abs(right[i]))>1e-6f) p->quiet_frames=0;
                else ++p->quiet_frames;
            }
            if (p->quiet_frames>=p->rate) p->idle=true;
        }
        return true;
    } catch (...) { return false; }
}
}
