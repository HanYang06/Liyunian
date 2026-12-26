//! 理与念格律 UI 系统的 token 运行时。
//!
//! 运行时把有序的 KV 源变成不可变、已预热的主题快照。
//! [`Token<T>`](Token) 是指向某个 key 的类型化句柄；`theme.get(handle)` 读取
//! 快照中缓存的转换结果。本 crate 不依赖任何 UI
//! 框架。
//!
//! # 示例
//!
//! ```
//! use gelv_token::{Color, Length, SourceToken, Token, TokenStore};
//!
//! const BG: Token<Color> = Token::new("color.bg.canvas");
//! const GAP: Token<Length> = Token::new("space.3");
//!
//! let snapshot = TokenStore::new()
//!     .mount(SourceToken::json_inline(
//!         "base",
//!         "inline-json",
//!         r##"{"color":{"bg":{"canvas":"#102030"}},"space":{"3":"8dp"}}"##,
//!     ))
//!     .require(BG)
//!     .require(GAP)
//!     .prepare()
//!     .expect("theme must prepare");
//!
//! assert_eq!(snapshot.get(GAP).dp(), 8.0);
//! assert!((snapshot.get(BG).r() - 16.0 / 255.0).abs() < f64::EPSILON);
//! ```

mod adapter;
mod composite;
mod context;
mod css;
mod error;
mod key;
mod raw;
mod snapshot;
mod store;
mod token;
mod value;

pub use adapter::{JsonAdapter, KvAdapter, SourceLocation, SourceToken, TomlAdapter};
pub use composite::{Elevation, ShadowLayer, TextStyle};
pub use context::{ParseContext, Resolved};
pub use css::CssAdapter;
pub use error::{AdapterError, Stage, TokenError, TokenValueError};
pub use key::is_valid_key;
pub use raw::{KvBatch, KvDiagnostic, KvEntry, RawValue};
pub use snapshot::ThemeSnapshot;
pub use store::TokenStore;
pub use token::{DemandSet, Token};
pub use value::{
    Color, Duration, Easing, FontFamily, FontStack, FontWeight, Length, Number, SignedLength,
    TokenValue,
};
