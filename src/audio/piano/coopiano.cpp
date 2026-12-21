// Coopiano by Peter Cooper, MIT, github.com/peterc/coopiano @ bba9e06713552fadf33d93490526ae9c2ab66112.
// Jap adds shared strike preparation, virtual soundboard pickups and room mix.
#include "piano_host.hpp"
#include <atomic>
#include <future>

namespace {
// Exactly one immutable table for the factory voicing. StrikeWorkspace must use
// the *same* Key (shared coefficients), not a freshly computed equivalent.
struct Contacts {
    std::vector<piano::Key> keys;
    std::array<std::vector<piano::ContactResponse>, 88> strikes;
    Contacts() {
        for (int k=21; k<=108; ++k) keys.push_back(piano::make_key(k, piano::Voicing{}));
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
const Contacts& contacts() {
    static const Contacts table;
    return table;
}
struct Grand {
    const Contacts& table = contacts();
    std::array<std::unique_ptr<piano::StrikeWorkspace>,88> work;
    instrument::Engine engine;
    piano_host::Adapter host;
    uint64_t seed = 1;
    unsigned quiet_frames = 0, rate;
    bool idle = true;
    int mic[2] = {64,64};
    int rpn_msb = 127, rpn_lsb = 127, range = 2, cents = 0;
    double bend = 0, mod = 0;
    void update_wheels() noexcept {
        engine.wheels(bend*(range+cents*0.01),mod*0.5,idle);
    }

    Grand(unsigned hz, size_t voices):engine(settings(voices)),host(engine),rate(hz) {
        for (size_t k=0;k<88;++k)
            work[k]=std::make_unique<piano::StrikeWorkspace>(table.keys[k], engine.settings().voice_options);
        host.prepare(rate,1024,0);
    }
    static instrument::Settings settings(size_t voices) {
        instrument::Settings s;
        s.maximum_voices=std::clamp<size_t>(voices,1,160);
        return s;
    }
};
}
extern "C" {
Grand* jap_grand_new(unsigned rate, size_t voices) noexcept {
    if (!piano_host::supported_rate(rate)) return nullptr;
    try { return new Grand(rate,voices); } catch (...) { return nullptr; }
}
void jap_grand_delete(Grand* p) noexcept { delete p; }
void jap_grand_reset(Grand* p) noexcept { p->host.reset(); p->idle=true;
    p->bend=p->mod=0; p->rpn_msb=p->rpn_lsb=127; p->seed=1; p->quiet_frames=0; }
void jap_grand_midi(Grand* p, uint8_t status,uint8_t key,uint8_t value) noexcept {
    const int ch=status&15;
    if (key>127 || value>127) return;
    switch (status&0xf0) {
        case 0x90:
            if (value) {
                const int index=std::clamp<int>(key,21,108)-21;
                auto& ws=*p->work[index];
                if (ws.prepare(p->table.strikes[index][value-1],p->seed++) &&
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
                case 91: p->engine.room_mix(value/127.0); break;
                case 120: jap_grand_reset(p); break;
                case 121:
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
