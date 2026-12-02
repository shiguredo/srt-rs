//! SRT (Secure Reliable Transport) の Sans I/O ライブラリ
//!
//! UDP ソケットやタイマーなどの外部入出力を持たず、受信バイト列の投入・送信バイト列の取得・
//! タイマー発火を利用側が駆動する Sans I/O 設計の SRT 実装を提供する。

pub mod buf;
pub mod crypto;
pub mod error;
pub mod srt_connection;
pub mod srt_handshake;
pub mod srt_packet;
pub mod srt_receiver;
pub mod srt_sender;
pub mod stream_id;
pub mod time;
