\version "2.24.0"
\header { title = "Tres voces" }
global = { \time 3/4 \tempo 4 = 96 }
flute = \relative c'' {
  \global
  r4 g8\p( a b c) | d2.~ | d4 b8( a g fis) | g2. \bar "|."
}
strings = \relative c' {
  \global
  e2\mp d4 | fis2 d4 | e8( g) c4 b | g2.
}
right = \relative c' {
  \global
  <c e g>2.\mp | <b d g>2 <a d fis>4 | <c e a>2 <d g b>4 | <d g b>2.
}
left = \relative c {
  \global \clef bass
  c4 g' e | d a' d, | a' e d | g,2.
}
\score {
  <<
    \new StaffGroup <<
      \new Staff \with { instrumentName = "Flauta" } \flute
      \new Staff \with { instrumentName = "Violín" } \strings
    >>
    \new PianoStaff \with { instrumentName = "Piano" } <<
      \new Staff = "right" \right
      \new Staff = "left" \left
    >>
  >>
  \layout {}
  \midi {}
}
