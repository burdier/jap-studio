// Choppin Grand calibration for the Coopiano fork. Built once per key.
#pragma once
#include <algorithm>
#include <array>
#include <cmath>

namespace piano::detail {

struct GrandResponse {
    std::array<double, 4> gain{1., 1., 1., 1.};
    double loss_scale = 1.;
    double added_loss = 0.;
    double tail_gain = 1.;
    static constexpr double slow_fraction = 0.25;

    double radiation(int partial) const noexcept {
        return gain[partial == 1 ? 0 : partial < 4 ? 1 : partial < 8 ? 2 : 3];
    }
};

inline GrandResponse grand_response(double midi) {
    // Alexander Holm, Salamander Grand Piano V3 (Yamaha C5). Each row
    // describes a measured minor third anchor, with linear interpolation
    // in dB. Columns 1–4 trim the radiated partial groups 1, 2–3, 4–7, 8+.
    // The final column is a signed decay correction, in dB/s.
    static constexpr double anchors[][5] = {
        // H1   H2–3  H4–7    H8+   loss     MIDI
        {-5.6,  0.5,  1.8, -1.6,  0.9},  // 21
        {-6.0, -3.8,  2.6, -0.4,  3.2},  // 24
        {-6.0, -1.8,  2.5,  1.2,  2.6},  // 27
        {-6.0,  0.3, -1.1,  2.2, -1.6},  // 30
        {-6.0,  0.0,  1.3,  0.0, -0.4},  // 33
        {-6.0, -0.1,  2.6,  3.1,  5.3},  // 36
        { 0.1,  0.0, -0.9,  3.3,  5.5},  // 39
        { 3.3, -2.2,  1.9,  1.7,  2.9},  // 42
        { 0.3, -0.8,  1.0, -0.5,  0.1},  // 45
        { 1.6, -2.7, -2.9, -5.7,  2.5},  // 48
        { 2.0, -0.9, -2.3, -2.1,  2.4},  // 51
        {-1.3,  2.1,  2.8, -0.4,  4.6},  // 54
        { 0.4, -0.2,  0.0,  0.2, -0.4},  // 57
        {-0.8,  1.9, -0.2,  1.0,  4.9},  // 60
        {-1.2,  3.4,  2.6,  5.4,  0.0},  // 63
        { 0.1, -0.1, -2.2,  2.8, -2.8},  // 66
        { 0.1, -1.0, -5.0,  0.5,  2.9},  // 69
        { 0.1, -3.1, -2.9,  0.0,  2.6},  // 72
        { 0.1, -3.1, -1.1,  0.0, -1.7},  // 75
        { 0.1, -3.7, -4.1,  0.0,  2.8},  // 78
        {-0.1,  3.9,  0.5,  0.1, -0.1},  // 81
        {-0.2,  6.0,  1.1,  0.6,  0.3},  // 84
        { 0.0,  0.3,  0.4,  0.1,  2.3},  // 87
        { 0.0, -0.6,  0.1,  0.1, -8.2},  // 90
        { 0.0,  2.8,  0.0,  0.0, -1.6},  // 93
        { 0.0, -1.5,  0.1,  0.1,  1.1},  // 96
        { 0.0, -0.8,  0.7,  0.7,  0.8},  // 99
        { 0.0,  2.4,  1.3,  1.3, -8.7},  // 102
        { 0.0, -0.8,  0.9,  0.9, -6.9},  // 105
        { 0.0,  6.0,  6.0,  6.0, -9.3},  // 108
    };
    constexpr int last = static_cast<int>(sizeof anchors / sizeof anchors[0]) - 1;
    static_assert(21 + 3 * last == 108);
    const double position = std::clamp((midi - 21.) / 3., 0., double(last));
    const int lower = std::min(int(position), last - 1);
    const double fraction = position - lower;
    auto interpolate = [&](int col) {
        const double a = anchors[lower][col];
        return a + fraction * (anchors[lower + 1][col] - a);
    };
    GrandResponse response;
    for (int i = 0; i < 4; ++i)
        response.gain[i] = std::pow(10., interpolate(i) / 20.);
    // Extra loss is additive. For a longer tail reduce the existing
    // dissipation proportionally so even the slowest mode remains passive.
    // A discrepancy of -3 dB/s relaxes both decay rates by 10%.
    const double slope = interpolate(4);
    response.added_loss = std::max(0., slope) * std::log(10.) / 20.;
    response.loss_scale = 1. + std::clamp(slope / 30., -0.35, 0.);
    // Applying the full extra loss to a held string also kills its
    // aftersound. Give the slow component only a quarter of that loss.
    // Reduce its initial share so the two loss envelopes meet at 1.2 s.
    constexpr double crossover_seconds = 1.2;
    response.tail_gain = std::exp(-crossover_seconds * (1. - GrandResponse::slow_fraction)
                                  * response.added_loss);
    return response;
}

} // namespace piano::detail
