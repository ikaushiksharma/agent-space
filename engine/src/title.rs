//! Finds window titles in terminal output: `ESC ] 0 ; title BEL`. They may be split across reads.

const MAX_TITLE: usize = 512;

#[derive(Default)]
pub struct TitleReader {
    state: State,
    text: Vec<u8>,
}

#[derive(Default, Clone, Copy, PartialEq)]
enum State {
    #[default]
    Text,
    Escape,
    Code,
    CodeEscape,
}

impl TitleReader {
    pub fn read(&mut self, data: &[u8], mut found: impl FnMut(String)) {
        for &byte in data {
            self.state = match (self.state, byte) {
                (State::Escape, b']') => {
                    self.text.clear();
                    State::Code
                }
                (State::Code, 0x07) | (State::CodeEscape, b'\\') => {
                    if let Some(title) = self.text.strip_prefix(b"0;").or(self.text.strip_prefix(b"2;")) {
                        found(String::from_utf8_lossy(title).into_owned());
                    }
                    State::Text
                }
                (State::Code, 0x1b) => State::CodeEscape,
                (State::Code, _) => {
                    // Other codes can be very long. Only their start matters here.
                    if self.text.len() < MAX_TITLE {
                        self.text.push(byte);
                    }
                    State::Code
                }
                (_, 0x1b) => State::Escape,
                _ => State::Text,
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_are_found_however_the_output_is_split() {
        let output = "a\x1b[1m\x1b]0;✳ One\x07b\x1b]8;;https://x.test\x1b\\link\x1b]2;◐ Two\x1b\\end".as_bytes();
        for size in 1..=output.len() {
            let (mut reader, mut titles) = (TitleReader::default(), Vec::new());
            for part in output.chunks(size) {
                reader.read(part, |title| titles.push(title));
            }
            assert_eq!(titles, ["✳ One", "◐ Two"], "in parts of {size}");
        }
    }
}
