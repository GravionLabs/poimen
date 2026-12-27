//! The characters a prompt for an agent may hold (#2521): what a reader of the text cannot see, or
//! what would act as a key, is refused by `agent.prompt` and by the MCP tool `prompt_agent`.

/// A character of a prompt text that is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HiddenChar {
    pub ch: char,
    /// Counted in characters from 1.
    pub position: usize,
}

impl HiddenChar {
    /// Whether it is a control character; else it is an invisible format character.
    pub fn is_control(self) -> bool {
        self.ch.is_control()
    }
}

/// The first control character other than newline and tab, or invisible format character (Unicode
/// category Cf), of `text`. U+200D is allowed inside an emoji. A caller that takes one line only
/// refuses newline and tab itself.
pub fn hidden_char(text: &str) -> Option<HiddenChar> {
    let chars: Vec<char> = text.chars().collect();
    chars.iter().enumerate().find_map(|(i, &ch)| {
        let hidden = match ch {
            '\n' | '\t' => false,
            '\u{200d}' => !joins_emoji(&chars, i),
            _ => ch.is_control() || is_format(ch),
        };
        hidden.then_some(HiddenChar {
            ch,
            position: i + 1,
        })
    })
}

/// Whether the U+200D at `i` is inside an emoji (`emoji_zwj_element` of UTS #51 without tag
/// characters): an emoji before it, with at most one U+FE0F or skin tone between, and one after it.
fn joins_emoji(chars: &[char], i: usize) -> bool {
    let mut before = chars[..i].iter().rev().copied();
    let base = match before.next() {
        Some('\u{fe0f}' | '\u{1f3fb}'..='\u{1f3ff}') => before.next(),
        other => other,
    };
    base.is_some_and(is_extended_pictographic)
        && chars
            .get(i + 1)
            .copied()
            .is_some_and(is_extended_pictographic)
}

/// Whether `c` is of Unicode category Cf (format), as of Unicode 15.1.
pub fn is_format(c: char) -> bool {
    matches!(
        c,
        '\u{ad}'
            | '\u{600}'..='\u{605}'
            | '\u{61c}'
            | '\u{6dd}'
            | '\u{70f}'
            | '\u{890}'..='\u{891}'
            | '\u{8e2}'
            | '\u{180e}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206f}'
            | '\u{feff}'
            | '\u{fff9}'..='\u{fffb}'
            | '\u{110bd}'
            | '\u{110cd}'
            | '\u{13430}'..='\u{1343f}'
            | '\u{1bca0}'..='\u{1bca3}'
            | '\u{1d173}'..='\u{1d17a}'
            | '\u{e0001}'
            | '\u{e0020}'..='\u{e007f}'
    )
}

/// Whether `c` has the property `Extended_Pictographic`, as of Unicode 16.0.
fn is_extended_pictographic(c: char) -> bool {
    matches!(
        c,
        '\u{a9}'
            | '\u{ae}'
            | '\u{203c}'
            | '\u{2049}'
            | '\u{2122}'
            | '\u{2139}'
            | '\u{2194}'..='\u{2199}'
            | '\u{21a9}'..='\u{21aa}'
            | '\u{231a}'..='\u{231b}'
            | '\u{2328}'
            | '\u{2388}'
            | '\u{23cf}'
            | '\u{23e9}'..='\u{23f3}'
            | '\u{23f8}'..='\u{23fa}'
            | '\u{24c2}'
            | '\u{25aa}'..='\u{25ab}'
            | '\u{25b6}'
            | '\u{25c0}'
            | '\u{25fb}'..='\u{25fe}'
            | '\u{2600}'..='\u{2605}'
            | '\u{2607}'..='\u{2612}'
            | '\u{2614}'..='\u{2685}'
            | '\u{2690}'..='\u{2705}'
            | '\u{2708}'..='\u{2712}'
            | '\u{2714}'
            | '\u{2716}'
            | '\u{271d}'
            | '\u{2721}'
            | '\u{2728}'
            | '\u{2733}'..='\u{2734}'
            | '\u{2744}'
            | '\u{2747}'
            | '\u{274c}'
            | '\u{274e}'
            | '\u{2753}'..='\u{2755}'
            | '\u{2757}'
            | '\u{2763}'..='\u{2767}'
            | '\u{2795}'..='\u{2797}'
            | '\u{27a1}'
            | '\u{27b0}'
            | '\u{27bf}'
            | '\u{2934}'..='\u{2935}'
            | '\u{2b05}'..='\u{2b07}'
            | '\u{2b1b}'..='\u{2b1c}'
            | '\u{2b50}'
            | '\u{2b55}'
            | '\u{3030}'
            | '\u{303d}'
            | '\u{3297}'
            | '\u{3299}'
            | '\u{1f000}'..='\u{1f0ff}'
            | '\u{1f10d}'..='\u{1f10f}'
            | '\u{1f12f}'
            | '\u{1f16c}'..='\u{1f171}'
            | '\u{1f17e}'..='\u{1f17f}'
            | '\u{1f18e}'
            | '\u{1f191}'..='\u{1f19a}'
            | '\u{1f1ad}'..='\u{1f1e5}'
            | '\u{1f201}'..='\u{1f20f}'
            | '\u{1f21a}'
            | '\u{1f22f}'
            | '\u{1f232}'..='\u{1f23a}'
            | '\u{1f23c}'..='\u{1f23f}'
            | '\u{1f249}'..='\u{1f3fa}'
            | '\u{1f400}'..='\u{1f53d}'
            | '\u{1f546}'..='\u{1f64f}'
            | '\u{1f680}'..='\u{1f6ff}'
            | '\u{1f774}'..='\u{1f77f}'
            | '\u{1f7d5}'..='\u{1f7ff}'
            | '\u{1f80c}'..='\u{1f80f}'
            | '\u{1f848}'..='\u{1f84f}'
            | '\u{1f85a}'..='\u{1f85f}'
            | '\u{1f888}'..='\u{1f88f}'
            | '\u{1f8ae}'..='\u{1f8ff}'
            | '\u{1f90c}'..='\u{1f93a}'
            | '\u{1f93c}'..='\u{1f945}'
            | '\u{1f947}'..='\u{1faff}'
            | '\u{1fc00}'..='\u{1fffd}'
    )
}

#[cfg(test)]
mod tests {
    use super::{HiddenChar, hidden_char};

    #[test]
    fn only_text_a_reader_sees_passes() {
        let accepted = [
            "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}",
            "\u{1f469}\u{1f3fd}\u{200d}\u{1f4bb}",
            "\u{1f3f3}\u{fe0f}\u{200d}\u{1f308}",
            "\u{1f468}\u{200d}\u{1f9b0}",
            "\u{2764}\u{fe0f}",
            "1\u{fe0f}\u{20e3}",
            "\u{1f1e9}\u{1f1ea}",
            "\u{1f44d}\u{1f3fd}",
            "first line\n\tsecond line",
        ];
        for text in accepted {
            assert_eq!(hidden_char(text), None, "{text:?}");
        }
        // The text, the refused character and its position.
        let refused = [
            ("a\u{200d}b", '\u{200d}', 2),
            ("\u{200d}\u{1f469}", '\u{200d}', 1),
            ("\u{1f469}\u{200d}", '\u{200d}', 2),
            ("\u{1f469}\u{200d}a", '\u{200d}', 2),
            ("a\u{200d}\u{1f469}", '\u{200d}', 2),
            ("\u{1f468}\u{200d}\u{200d}\u{1f469}", '\u{200d}', 2),
            ("\u{1f468}\u{fe0f}\u{fe0f}\u{200d}\u{1f469}", '\u{200d}', 4),
            ("\u{2764}\u{fe0e}\u{200d}\u{1f525}", '\u{200d}', 3),
            ("a\u{200b}", '\u{200b}', 2),
            ("a\u{202e}", '\u{202e}', 2),
            ("a\u{2066}", '\u{2066}', 2),
            ("\u{feff}a", '\u{feff}', 1),
            ("a\u{ad}", '\u{ad}', 2),
            ("\u{1f3f4}\u{e0067}\u{e0062}\u{e007f}", '\u{e0067}', 2),
            ("\u{1f3f4}\u{e0020}", '\u{e0020}', 2),
            ("\u{1f3f4}\u{e007f}", '\u{e007f}', 2),
            // The position counts characters, not bytes.
            ("é🙂\x1b[A", '\x1b', 3),
            ("a\rb", '\r', 2),
            ("\x03", '\x03', 1),
            ("a\x7f", '\x7f', 2),
            ("a\u{9b}", '\u{9b}', 2),
        ];
        for (text, ch, position) in refused {
            assert_eq!(
                hidden_char(text),
                Some(HiddenChar { ch, position }),
                "{text:?}"
            );
        }
    }
}
