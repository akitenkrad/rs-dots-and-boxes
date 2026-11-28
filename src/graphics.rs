//! 端末画像方式の判定と，1 セルあたりの画素数の管理．
//!
//! 中身は [`term_graphics::graphics`] にある．`crate::graphics::…` のパスで使えるように再エクスポートする．
//! 判定理由の英日の文言は [`crate::i18n::GraphicsReasonText`] が持つ．

pub use term_graphics::graphics::*;
