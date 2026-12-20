\version "2.26.0"
\header { title = "Jap Studio — Piano 01" tagline = ##f }
\score {
  \new PianoStaff <<
    \new Staff = "upper" {
      \clef treble
      \key c \major
      \time 4/4
      \tempo 4 = 96
      e''4 e''8 f'' g''4 e'' |
      c''4 c''8 d'' e''2 |
      f''4 a'' g'' f'' |
      d''8 e'' f'' d'' c''2 |
    }
    \new Staff = "lower" {
      \clef bass
      \key c \major
      \time 4/4
      <c e g>2 <c e g> |
      <a, c e>2 <a, c e> |
      <f, a, c>2 <f, a, c> |
      <g, b, d>2 <c e g> |
    }
  >>
  \layout {}
  \midi {}
}
