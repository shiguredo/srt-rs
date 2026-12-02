//! Buf (バイト列の読み書き) のプロパティベーステスト

use noprop::TestResult;
use shiguredo_srt::buf::{
    read_bytes, read_u16, read_u32, read_u64, write_bytes, write_u16, write_u32, write_u64,
};

/// 16-bit 値を書き込んで読み戻すと元の値になることを確認する
#[test]
fn prop_u16_roundtrip() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(1000, |ctx| {
        let value = noprop::sample_u16(ctx);
        let mut buf = Vec::new();
        write_u16(&mut buf, value);
        let mut slice = buf.as_slice();
        let read = read_u16(&mut slice).expect("書き込んだ 16-bit 値の読み取りは成功する想定");
        assert_eq!(value, read, "16-bit 値のラウンドトリップが一致しない");
        assert!(
            slice.is_empty(),
            "16-bit 値の読み取り後に余剰バイトが残っている"
        );
        Ok(())
    })?;
    Ok(())
}

/// 32-bit 値を書き込んで読み戻すと元の値になることを確認する
#[test]
fn prop_u32_roundtrip() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(1000, |ctx| {
        let value = noprop::sample_u32(ctx);
        let mut buf = Vec::new();
        write_u32(&mut buf, value);
        let mut slice = buf.as_slice();
        let read = read_u32(&mut slice).expect("書き込んだ 32-bit 値の読み取りは成功する想定");
        assert_eq!(value, read, "32-bit 値のラウンドトリップが一致しない");
        assert!(
            slice.is_empty(),
            "32-bit 値の読み取り後に余剰バイトが残っている"
        );
        Ok(())
    })?;
    Ok(())
}

/// 64-bit 値を書き込んで読み戻すと元の値になることを確認する
#[test]
fn prop_u64_roundtrip() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(1000, |ctx| {
        let value = noprop::sample_u64(ctx);
        let mut buf = Vec::new();
        write_u64(&mut buf, value);
        let mut slice = buf.as_slice();
        let read = read_u64(&mut slice).expect("書き込んだ 64-bit 値の読み取りは成功する想定");
        assert_eq!(value, read, "64-bit 値のラウンドトリップが一致しない");
        assert!(
            slice.is_empty(),
            "64-bit 値の読み取り後に余剰バイトが残っている"
        );
        Ok(())
    })?;
    Ok(())
}

/// 任意のバイト列を書き込んで読み戻すと元のバイト列になることを確認する
#[test]
fn prop_bytes_roundtrip() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(1000, |ctx| {
        // 空のバイト列から 256 バイトまでを対象にする
        let len = noprop::sample_usize_in(ctx, 0..256);
        let data = noprop::sample_bytes_vec(ctx, len);
        let mut buf = Vec::new();
        write_bytes(&mut buf, &data);
        let mut slice = buf.as_slice();
        let read = read_bytes(&mut slice, len).expect("書き込んだバイト列の読み取りは成功する想定");
        assert_eq!(data, read, "バイト列のラウンドトリップが一致しない");
        assert!(
            slice.is_empty(),
            "バイト列の読み取り後に余剰バイトが残っている"
        );
        Ok(())
    })?;
    Ok(())
}
