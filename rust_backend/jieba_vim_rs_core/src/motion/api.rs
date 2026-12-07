// Copyright 2024-2026 Kaiwen Wu. All Rights Reserved.
//
// Licensed under the Apache License, Version 2.0 (the "License"); you may not
// use this file except in compliance with the License. You may obtain a copy
// of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS, WITHOUT
// WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied. See the
// License for the specific language governing permissions and limitations
// under the License.

//! The main interface of module [`jieba_vim_rs_core::motion`](crate::motion).

use crate::BufferLike;
use crate::token::{JiebaPlaceholder, Token, TokenLike, TokenType, Tokenizer};

use super::core::buffer::ParsedBuffer;
use super::core::cword;

pub struct WordMotion<C> {
    pub(super) tokenizer: Tokenizer<C>,
}

/// Output types related to FFI bindings.
pub mod ffi {
    pub use crate::motion::core::position::ffi::{
        CursorPositionCurswant, Position,
    };

    pub struct NmapOutput {
        pub cursor: Position,
        pub prevent_change: &'static [u8],
    }

    pub struct XmapOutput {
        pub langle: Position,
        pub rangle: Position,
        pub visualmode: &'static [u8],
        pub prevent_change: &'static [u8],
    }

    pub struct OmapOutput {
        pub cursor: Position,
        pub langle: Position,
        pub rangle: Position,
        pub visualmode: &'static [u8],
        pub selection: &'static [u8],
        pub prevent_change: &'static [u8],
    }

    pub struct ImapOutput {
        pub cursor: Position,
    }

    pub struct CwordOutput {
        pub first_char: usize,
        pub last_char: usize,
        pub last_char1: usize,
        pub prevent_change: &'static [u8],
    }

    #[derive(Debug, PartialEq, Eq, Clone, Copy)]
    pub struct TokenOutput {
        pub first_char: usize,
        pub last_char: usize,
        pub last_char1: usize,
        pub ty: &'static str,
        pub cword: bool,
    }
}

impl From<Token> for ffi::TokenOutput {
    fn from(token: Token) -> Self {
        Self {
            first_char: token.first_char(),
            last_char: token.last_char(),
            last_char1: token.last_char1(),
            ty: match token.ty {
                TokenType::Word => "word",
                TokenType::Space => "space",
            },
            cword: token.cword,
        }
    }
}

/// Output types for inner-crate use.
mod inner {
    use crate::motion::core::position::Position;

    use super::ffi;

    /// Visualmode used in xmap.
    #[derive(Debug, PartialEq, Eq, Clone, Copy)]
    pub enum VisualMode {
        Char,
        Line,
        // Vim and neovim do not agree on the byte representation value
        // (neovim: b"\x16", vim: br"\u0016"). We have to save the original
        // bytes here and output using the exact same bytes to please the
        // verifier.
        Block(&'static [u8]),
    }

    impl From<&[u8]> for VisualMode {
        fn from(value: &[u8]) -> Self {
            match value {
                b"v" => Self::Char,
                b"V" => Self::Line,
                b"\x16" => Self::Block(b"\x16"),
                br"\<C-v>" => Self::Block(br"\<C-v>"),
                br"\u0016" => Self::Block(br"\u0016"),
                bs => panic!("cannot convert bytes `{:?}` to VisualMode", bs),
            }
        }
    }

    /// Output selection used to select operation range in omap.
    #[derive(Debug, PartialEq, Eq, Clone, Copy)]
    pub enum MotionType {
        /// Inclusive selection by characters.
        CharInclusive,
        /// Exclusive selection by characters.
        CharExclusive,
        /// Selection by line (always inclusive).
        LineInclusive,
    }

    pub struct NmapOutput {
        pub cursor: Position,
        pub prevent_change: bool,
    }

    pub struct XmapOutput {
        pub langle: Position,
        pub rangle: Position,
        pub visualmode: VisualMode,
        pub prevent_change: bool,
    }

    pub struct OmapOutput {
        pub cursor: Position,
        pub langle: Position,
        pub rangle: Position,
        pub mtype: MotionType,
        pub prevent_change: bool,
    }

    pub struct ImapOutput {
        pub cursor: Position,
    }

    fn to_prevent_change(prevent_change: bool) -> &'static [u8] {
        if prevent_change { b"1" } else { b"0" }
    }

    impl From<NmapOutput> for ffi::NmapOutput {
        fn from(value: NmapOutput) -> Self {
            Self {
                cursor: value.cursor.into(),
                prevent_change: to_prevent_change(value.prevent_change),
            }
        }
    }

    impl From<XmapOutput> for ffi::XmapOutput {
        fn from(value: XmapOutput) -> Self {
            Self {
                langle: value.langle.into(),
                rangle: value.rangle.into(),
                visualmode: match value.visualmode {
                    VisualMode::Char => b"v",
                    VisualMode::Line => b"V",
                    VisualMode::Block(v) => v,
                },
                prevent_change: to_prevent_change(value.prevent_change),
            }
        }
    }

    impl From<OmapOutput> for ffi::OmapOutput {
        fn from(value: OmapOutput) -> Self {
            let (visualmode, selection) = match value.mtype {
                MotionType::CharInclusive => (b"v", b"inclusive".as_ref()),
                MotionType::CharExclusive => (b"v", b"exclusive".as_ref()),
                MotionType::LineInclusive => (b"V", b"inclusive".as_ref()),
            };
            Self {
                cursor: value.cursor.into(),
                langle: value.langle.into(),
                rangle: value.rangle.into(),
                visualmode,
                selection,
                prevent_change: to_prevent_change(value.prevent_change),
            }
        }
    }

    impl From<ImapOutput> for ffi::ImapOutput {
        fn from(value: ImapOutput) -> Self {
            Self {
                cursor: value.cursor.into(),
            }
        }
    }
}

pub(crate) use inner::{
    ImapOutput, MotionType, NmapOutput, OmapOutput, VisualMode, XmapOutput,
};

impl<C> WordMotion<C> {
    pub fn new(tokenizer: Tokenizer<C>) -> Self {
        Self { tokenizer }
    }

    pub fn get_tokenizer_mut(&mut self) -> &mut Tokenizer<C> {
        &mut self.tokenizer
    }
}

impl<C: JiebaPlaceholder> WordMotion<C> {
    pub fn nmap<B: BufferLike + ?Sized>(
        &mut self,
        buffer: &B,
        motion: &[u8],
        cursor: ffi::CursorPositionCurswant,
        count: u64,
    ) -> Result<ffi::NmapOutput, B::Error> {
        let count = count.max(1);
        let cursor = cursor.into();
        let output = match motion {
            b"w" | b"W" => {
                self.nmap_w(buffer, cursor, count, motion[0] == b'w')
            }
            b"b" | b"B" => {
                self.nmap_b(buffer, cursor, count, motion[0] == b'b')
            }
            b"e" | b"E" => {
                self.nmap_e(buffer, cursor, count, motion[0] == b'e')
            }
            b"ge" | b"gE" => {
                self.nmap_ge(buffer, cursor, count, motion[1] == b'e')
            }
            _ => unreachable!("invalid motion key sequence: {:?}", motion),
        }?;
        Ok(output.into())
    }

    pub fn xmap<B: BufferLike + ?Sized>(
        &mut self,
        buffer: &B,
        visualmode: &[u8],
        motion: &[u8],
        visual_begin: ffi::Position,
        visual_end: ffi::Position,
        count: u64,
    ) -> Result<ffi::XmapOutput, B::Error> {
        let count = count.max(1);
        let visualmode = visualmode.into();
        let visual_begin = visual_begin.into();
        let visual_end = visual_end.into();
        let output = match motion {
            b"w" | b"W" => self.xmap_w(
                buffer,
                visualmode,
                visual_begin,
                visual_end,
                count,
                motion[0] == b'w',
            ),
            b"b" | b"B" => self.xmap_b(
                buffer,
                visualmode,
                visual_begin,
                visual_end,
                count,
                motion[0] == b'b',
            ),
            b"e" | b"E" => self.xmap_e(
                buffer,
                visualmode,
                visual_begin,
                visual_end,
                count,
                motion[0] == b'e',
            ),
            b"ge" | b"gE" => self.xmap_ge(
                buffer,
                visualmode,
                visual_begin,
                visual_end,
                count,
                motion[1] == b'e',
            ),
            b"iw" | b"iW" => self.xmap_iw(
                buffer,
                visualmode,
                visual_begin,
                visual_end,
                count,
                motion[1] == b'w',
            ),
            b"aw" | b"aW" => self.xmap_aw(
                buffer,
                visualmode,
                visual_begin,
                visual_end,
                count,
                motion[1] == b'w',
            ),
            _ => unreachable!("invalid motion key sequence: {:?}", motion),
        }?;
        Ok(output.into())
    }

    pub fn omap<B: BufferLike + ?Sized>(
        &mut self,
        buffer: &B,
        motion: &[u8],
        cursor: ffi::CursorPositionCurswant,
        count: u64,
        operator: &[u8],
    ) -> Result<ffi::OmapOutput, B::Error> {
        let count = count.max(1);
        let cursor = cursor.into();
        let output = match motion {
            b"w" | b"W" => {
                self.omap_w(buffer, cursor, count, motion[0] == b'w', operator)
            }
            b"b" | b"B" => {
                self.omap_b(buffer, cursor, count, motion[0] == b'b', operator)
            }
            b"e" | b"E" => {
                self.omap_e(buffer, cursor, count, motion[0] == b'e', operator)
            }
            b"ge" | b"gE" => {
                self.omap_ge(buffer, cursor, count, motion[1] == b'e', operator)
            }
            b"iw" | b"iW" => {
                self.omap_iw(buffer, cursor, count, motion[1] == b'w', operator)
            }
            b"aw" | b"aW" => {
                self.omap_aw(buffer, cursor, count, motion[1] == b'w', operator)
            }
            _ => unreachable!("invalid motion key sequence: {:?}", motion),
        }?;
        Ok(output.into())
    }

    pub fn imap<B: BufferLike + ?Sized>(
        &mut self,
        buffer: &B,
        motion: &[u8],
        cursor: ffi::CursorPositionCurswant,
    ) -> Result<ffi::ImapOutput, B::Error> {
        let output = match motion {
            // \<C-W>
            b"\x17" | b"\\u0017" => self.imap_ctrl_w(buffer, cursor.into()),
            // \<C-Left>. Also accepting double-backslash version due to json-
            // decoding issue in Vim. Same below.
            b"\x80\xfdU" | b"\\u0080\\u00fdU" | b"\\\\u0080\\\\u00fdU" => {
                self.imap_ctrl_left(buffer, cursor.into())
            }
            // \<C-Right>
            b"\x80\xfdV" | b"\\u0080\\u00fdV" | b"\\\\u0080\\\\u00fdV" => {
                self.imap_ctrl_right(buffer, cursor.into())
            }
            // \<S-Left>
            b"\x80#4" | b"\\u0080#4" | b"\\\\u0080#4" => {
                self.imap_shift_left(buffer, cursor.into())
            }
            // \<S-Right>
            b"\x80%i" | b"\\u0080%i" | b"\\\\u0080%i" => {
                self.imap_shift_right(buffer, cursor.into())
            }
            _ => unreachable!("invalid motion key sequence: {:?}", motion),
        }?;
        Ok(output.into())
    }

    pub fn cword<B: BufferLike + ?Sized>(
        &mut self,
        buffer: &B,
        cursor: ffi::CursorPositionCurswant,
        word: bool,
    ) -> Result<ffi::CwordOutput, B::Error> {
        let mut buffer = ParsedBuffer::new(buffer, &self.tokenizer, word);
        let token_opt = cword::find_cword(&mut buffer, &cursor.into())?;
        let output = match token_opt {
            Some(t) => ffi::CwordOutput {
                first_char: t.first_char(),
                last_char: t.last_char(),
                last_char1: t.last_char1(),
                prevent_change: b"0",
            },
            None => ffi::CwordOutput {
                first_char: 0,
                last_char: 0,
                last_char1: 0,
                prevent_change: b"1",
            },
        };
        Ok(output)
    }

    pub fn ctoken<B: BufferLike + ?Sized>(
        &mut self,
        buffer: &B,
        cursor: ffi::CursorPositionCurswant,
        word: bool,
    ) -> Result<ffi::CwordOutput, B::Error> {
        let mut buffer = ParsedBuffer::new(buffer, &self.tokenizer, word);
        let token_opt = cword::find_ctoken(&mut buffer, &cursor.into())?;
        let output = match token_opt {
            Some(t) => ffi::CwordOutput {
                first_char: t.first_char(),
                last_char: t.last_char(),
                last_char1: t.last_char1(),
                prevent_change: b"0",
            },
            None => ffi::CwordOutput {
                first_char: 0,
                last_char: 0,
                last_char1: 0,
                prevent_change: b"1",
            },
        };
        Ok(output)
    }

    pub fn cut_hmm<B: BufferLike + ?Sized>(
        &self,
        buffer: &B,
        lnum: usize,
        word: bool,
    ) -> Result<Vec<ffi::TokenOutput>, B::Error> {
        let line = buffer.getline(lnum)?;
        Ok(self
            .tokenizer
            .parse_str1(&line, word)
            .into_iter()
            .map(Into::into)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use crate::token::Tokenizer;
    use crate::token::jieba::KeywordCutter;

    use super::WordMotion;
    use super::ffi::TokenOutput;

    fn slice_token<'a>(line: &'a str, token: &TokenOutput) -> &'a str {
        &line[token.first_char - 1..token.last_char1 - 1]
    }

    #[test]
    fn test_cut_hmm_word_and_bigword() {
        let tokenizer = Tokenizer::new(
            KeywordCutter::new(["你好".to_string(), "世界".to_string()]),
            "@,48-57,_",
        );
        let wm = WordMotion::new(tokenizer);
        let line = "你好，世界 hello,  world";
        let buffer = vec![line.to_string()];

        let tokens = wm.cut_hmm(&buffer, 1, true).unwrap();
        let summary: Vec<(&str, &str, bool)> = tokens
            .iter()
            .map(|t| (slice_token(line, t), t.ty, t.cword))
            .collect();
        assert_eq!(
            summary,
            vec![
                ("你好", "word", true),
                ("，", "word", false),
                ("世界", "word", true),
                (" ", "space", false),
                ("hello", "word", true),
                (",", "word", false),
                ("  ", "space", false),
                ("world", "word", true),
            ]
        );
        assert_eq!(tokens[0].first_char, 1);
        assert_eq!(tokens[0].last_char, 4);
        assert_eq!(tokens[0].last_char1, 7);

        let bigwords = wm.cut_hmm(&buffer, 1, false).unwrap();
        let summary: Vec<(&str, &str, bool)> = bigwords
            .iter()
            .map(|t| (slice_token(line, t), t.ty, t.cword))
            .collect();
        assert_eq!(
            summary,
            vec![
                ("你好，", "word", true),
                ("世界", "word", true),
                (" ", "space", false),
                ("hello,", "word", true),
                ("  ", "space", false),
                ("world", "word", true),
            ]
        );
    }

    #[test]
    fn test_cut_hmm_empty_and_multiline() {
        let tokenizer = Tokenizer::new(
            KeywordCutter::new(["测试".to_string(), "分词".to_string()]),
            "@,48-57,_",
        );
        let wm = WordMotion::new(tokenizer);
        let buffer = vec!["".to_string(), "测试分词".to_string()];

        assert!(wm.cut_hmm(&buffer, 1, true).unwrap().is_empty());

        let tokens = wm.cut_hmm(&buffer, 2, true).unwrap();
        let slices: Vec<&str> =
            tokens.iter().map(|t| slice_token(&buffer[1], t)).collect();
        assert_eq!(slices, vec!["测试", "分词"]);
        assert!(wm.cut_hmm(&buffer, 3, true).is_err());
    }

    #[test]
    fn test_cut_hmm_respects_isk() {
        let tokenizer = Tokenizer::new(KeywordCutter::new([]), "a-z");
        let mut wm = WordMotion::new(tokenizer);
        let buffer = vec!["foo-bar".to_string()];

        let tokens = wm.cut_hmm(&buffer, 1, true).unwrap();
        let slices: Vec<(&str, bool)> = tokens
            .iter()
            .map(|t| (slice_token(&buffer[0], t), t.cword))
            .collect();
        assert_eq!(slices, vec![("foo", true), ("-", false), ("bar", true)]);

        wm.get_tokenizer_mut()
            .try_set_word_predicate("a-z,-")
            .unwrap();
        let tokens = wm.cut_hmm(&buffer, 1, true).unwrap();
        let slices: Vec<(&str, bool)> = tokens
            .iter()
            .map(|t| (slice_token(&buffer[0], t), t.cword))
            .collect();
        assert_eq!(slices, vec![("foo-bar", true)]);
    }
}
