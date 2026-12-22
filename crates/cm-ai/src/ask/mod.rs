//! Ask your recordings (ASK, `specs/features/22-ask-library.md`): retrieval, the answer prompt and
//! the "cited or silent" check.
//!
//! `answer` is taken from WiseMann (craft-mann/wisemann, `wm-answer`, Apache-2.0, same maintainer,
//! copied on Dec 18, 2026; see `NOTICE`). It is pure: the model and the scorer are passed in.
//! A recording's chunk is a [`PassageRef`]: `path` holds the recording's title, `section` the time
//! range ("12:30 to 13:10"), `file_id` the capture id and `id` the chunk id.

pub mod answer;
pub mod chunk;
pub mod embedding;
pub mod index;
pub mod respond;
pub mod retrieve;
pub mod vector;

/// A passage with where it came from: everything a citation needs.
#[derive(Debug, Clone, PartialEq)]
pub struct PassageRef {
    pub id: String,
    pub file_id: String,
    pub path: String,
    pub file_sha256: String,
    pub page: Option<u32>,
    pub section: Option<String>,
    pub char_start: usize,
    pub char_end: usize,
    pub text: String,
    /// The text came from speech recognition, so it may contain mistakes. Always true for a
    /// transcript chunk.
    pub recognised: bool,
}
