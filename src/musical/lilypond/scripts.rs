//! Non-timed directives and legacy aliases. Consume only known arguments.
use super::{Reader, Voice};
use crate::musical::notation::VOLUME;

pub(super) fn alias(word: &str) -> &str {
    match word {
        "\\sf" | "\\fz" | "\\sff" | "\\sffz" => "\\sfz",
        "\\sfp" => "\\fp",
        "\\sustainDown" => "\\sustainOn",
        "\\sustainUp" => "\\sustainOff",
        "\\prallprall" | "\\upprall" | "\\downprall" | "\\lineprall" | "\\prallup"
        | "\\pralldown" => "\\prall",
        "\\downmordent" | "\\upmordent" | "\\prallmordent" => "\\mordent",
        _ => word,
    }
}
impl Reader<'_> {
    pub(super) fn tweak(&mut self) -> Result<(), String> {
        self.take()?;
        while matches!(self.peek(), "." | "-") {
            self.take()?;
            self.take()?;
        }
        self.value()?;
        Ok(())
    }
    pub(super) fn script(&mut self, v: &mut Voice, word: &str) -> Result<bool, String> {
        let word = alias(word);
        if let Some(i) = VOLUME.iter().position(|s| s.command() == word) {
            v.velocity = [20, 32, 48, 64, 80, 100, 120, 127, 112, 88][i];
            v.pending_dynamic = Some(VOLUME[i]);
            return Ok(true);
        }
        match word {
            w if w.starts_with("#(make-dynamic-script")
                || w.starts_with("#(make-span-event 'TextSpanEvent ")
                || w.starts_with("#(make-music 'CrescendoEvent")
                || w.starts_with("#(make-music 'DecrescendoEvent") => {}
            "-" | "^" | "_" if self.peek().starts_with("#(make-dynamic-script ") => {
                self.take()?;
            }
            "\\bookOutputSuffix" | "\\bookOutputName" | "\\finger" => {
                self.value()?;
            }
            "\\phrasingSlurDashed"
            | "\\arpeggioArrowUp"
            | "\\arpeggioArrowDown"
            | "\\arpeggioNormal"
            | "\\arpeggio"
            | "\\open" => {}
            "_" | "^" if matches!(self.peek(), "(" | ")") => {
                self.take()?;
            }
            w if w.starts_with("#'(")
                && w.ends_with(')')
                && w[3..w.len() - 1]
                    .split_whitespace()
                    .all(|s| s == "." || s.parse::<f64>().is_ok()) => {}
            "\\crossStaff"
            | "\\newSpacingSection"
            | "\\laissezVibrer"
            | "\\unaCorda"
            | "\\treCorde"
            | "\\deprecatedendcresc"
            | "\\deprecatedenddim" => {}
            "\\overrideProperty" => {
                self.eat("#")?;
                self.take()?;
                while matches!(self.peek(), "." | "-") {
                    self.take()?;
                    self.take()?;
                }
                if self.peek().starts_with("#'") && !self.peek().starts_with("#'(") {
                    self.take()?;
                }
                self.value()?;
            }
            "\\dimTextDim" | "\\dimTextDecresc" | "\\crescTextCresc" | "\\tiny" | "\\small"
            | "\\normalsize" | "\\large" | "\\huge" | "\\teeny" => {}
            "\\accidentalStyle" | "\\omit" | "\\undo" => {
                self.take()?;
                while matches!(self.peek(), "-" | ".") {
                    self.take()?;
                    self.take()?;
                }
            }
            "\\setTextCresc"
            | "\\setTextDecresc"
            | "\\setTextDim"
            | "\\setHairpinCresc"
            | "\\setHairpinDecresc"
            | "\\setHairpinDim"
            | "\\crescHairpin"
            | "\\dimHairpin"
            | "\\tieDotted"
            | "\\tieDashed"
            | "\\tieSolid"
            | "\\dotsUp"
            | "\\dotsDown"
            | "\\dotsNeutral"
            | "\\repeatTie"
            | "\\glissando"
            | "\\downbow"
            | "\\upbow"
            | "\\compressFullBarRests"
            | "\\compressEmptyMeasures"
            | "\\deprecateddim"
            | "\\deprecatedcresc"
            | "\\endcresc"
            | "\\enddim"
            | "\\enddecresc"
            | "\\endcr"
            | "\\cr"
            | "\\sp"
            | "\\rfz"
            | "\\pppp"
            | "\\ffff"
            | "("
            | ")" => {}
            "-" if matches!(self.peek(), "." | ">" | "!" | "^" | "_" | "-") => {
                self.take()?;
            }

            "\\ottava" | "\\rightHandFinger" | "\\barNumberCheck" => {
                self.value()?;
            }
            "\\tweak" => self.tweak()?,
            "\\tupletSpan" => {
                if !self.eat("\\default")? {
                    self.duration(0.)?;
                }
            }
            "["
            | "]"
            | "\\("
            | "\\)"
            | "\\<"
            | "\\>"
            | "\\!"
            | "\\sustainOn"
            | "\\sustainOff"
            | "\\segno"
            | "\\coda"
            | "\\fermataMarkup"
            | "\\fermata"
            | "\\trill"
            | "\\turn"
            | "\\prall"
            | "\\mordent"
            | "\\startTextSpan"
            | "\\stopTextSpan"
            | "\\textSpannerUp"
            | "\\textSpannerDown"
            | "\\startTrillSpan"
            | "\\stopTrillSpan"
            | "\\slurDotted"
            | "\\slurDashed"
            | "\\slurSolid"
            | "\\phrasingSlurDown"
            | "\\phrasingSlurUp"
            | "\\phrasingSlurNeutral"
            | "\\shiftOn"
            | "\\shiftOff"
            | "\\shiftOnn"
            | "\\shiftOnnn"
            | "\\noPageBreak"
            | "\\pageTurn"
            | "\\mergeDifferentlyDottedOn"
            | "\\mergeDifferentlyHeadedOn"
            | "\\mergeDifferentlyDottedOff"
            | "\\mergeDifferentlyHeadedOff"
            | "\\cadenzaOn"
            | "\\cadenzaOff"
            | "\\hideNotes"
            | "\\unHideNotes"
            | "\\stopStaff"
            | "\\startStaff"
            | "\\melisma"
            | "\\melismaEnd"
            | "\\cresc"
            | "\\decresc"
            | "\\dim"
            | "\\espressivo"
            | "\\1"
            | "\\2"
            | "\\3"
            | "\\4"
            | "\\5"
            | "\\6"
            | "\\7"
            | "\\8" => {}
            "^" | "_" | "-"
                if self.peek().starts_with('\\') || matches!(self.peek(), "[" | "]") => {}
            w if w.starts_with("#(define afterGraceFraction (cons ")
                || w.starts_with("#(revert-auto-beam-setting ")
                || w.starts_with("#(set-octavation ")
                || w.starts_with("#(override-auto-beam-setting ") => {}
            _ => return Ok(false),
        }
        Ok(true)
    }
}
