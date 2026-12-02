//! error モジュールと buf モジュールのエラーパスの単体テスト
//!
//! PBT では生成しにくいバッファ長の境界 (一致・超過・不足・空) に対する読み取り結果を検証する。

use shiguredo_srt::buf::read_u32;
use shiguredo_srt::error::ErrorKind;

/// バッファ長が必要バイト数とちょうど一致する場合に読み取りが成功することを確認する
#[test]
fn test_read_with_exact_buffer() {
    // 4 バイトの読み取りに対して 4 バイトのバッファを渡す境界ケース
    let buf = [0u8; 4];
    let mut slice = buf.as_slice();
    let result = read_u32(&mut slice);
    assert!(result.is_ok());
}

/// バッファ長が必要バイト数を上回る場合に、余剰を残して読み取りが成功することを確認する
#[test]
fn test_read_with_larger_buffer() {
    let buf = [0u8; 8];
    let mut slice = buf.as_slice();
    let result = read_u32(&mut slice);
    assert!(result.is_ok());
}

/// バッファ長が必要バイト数を下回る場合に InsufficientBuffer を返すことを確認する
#[test]
fn test_read_with_too_small_buffer() {
    // 1 バイト不足させ、エラー種別まで検証する
    let buf = [0u8; 3];
    let mut slice = buf.as_slice();
    let result = read_u32(&mut slice);
    assert!(result.is_err());
    assert_eq!(result.unwrap_err().kind, ErrorKind::InsufficientBuffer);
}

/// 空のバッファを渡した場合に読み取りがエラーになることを確認する
#[test]
fn test_read_with_empty_buffer() {
    let buf: [u8; 0] = [];
    let mut slice = buf.as_slice();
    let result = read_u32(&mut slice);
    assert!(result.is_err());
}
