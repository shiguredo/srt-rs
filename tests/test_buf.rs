//! buf モジュールの公開 API の単体テスト
//!
//! PBT では生成しにくい不正な UTF-8 と、バイト数が読み取り対象と一致する境界を検証する。

use shiguredo_srt::buf::read_utf8;

/// 不正な UTF-8 バイト列を指定バイト数だけ読み取ると、文字列化に失敗することを確認する
#[test]
fn test_read_utf8_invalid() {
    // 0xFF 0xFE 0xFD は UTF-8 として解釈できないバイト列
    let invalid_utf8 = vec![0xFF, 0xFE, 0xFD];
    let mut slice = invalid_utf8.as_slice();
    let result = read_utf8(&mut slice, 3);
    assert!(result.is_err());
}

/// 有効な UTF-8 バイト列を指定バイト数ちょうど読み取れることを確認する
#[test]
fn test_read_utf8_valid() {
    // 読み取りバイト数をバッファ長と一致させ、境界ちょうどの成功を確認する
    let data = b"hello";
    let mut slice = data.as_slice();
    let result = read_utf8(&mut slice, 5).expect("有効な UTF-8 の読み取りは成功する想定");
    assert_eq!(result, "hello");
}
