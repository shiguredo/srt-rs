//! Timestamp のプロパティベーステスト

use noprop::TestResult;
use shiguredo_srt::time::Timestamp;

/// マイクロ秒から生成した Timestamp が同じマイクロ秒を返すことを確認する
#[test]
fn prop_from_micros_roundtrip() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(1000, |ctx| {
        let micros = noprop::sample_u64(ctx);
        let ts = Timestamp::from_micros(micros);
        assert_eq!(
            ts.as_micros(),
            micros,
            "生成時のマイクロ秒と取得したマイクロ秒が一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// 加算がオーバーフローしない範囲では、マイクロ秒の単純加算と一致することを確認する
#[test]
fn prop_add_micros() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(1000, |ctx| {
        // 加算結果が u64 に収まるように、元の時刻を上限から加算幅の分だけ下げる
        let add_micros = noprop::sample_u64_in(ctx, 0..=1_000_000);
        let base = noprop::sample_u64_in(ctx, 0..=(u64::MAX - add_micros));
        let ts = Timestamp::from_micros(base);
        let result = ts.add_micros(add_micros);
        assert_eq!(
            result.as_micros(),
            base + add_micros,
            "オーバーフローしない加算結果が一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// 飽和減算が、符号なし整数の飽和減算と同じ結果になることを確認する
#[test]
fn prop_saturating_sub() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(1000, |ctx| {
        let a = noprop::sample_u64_in(ctx, 0..1_000_000);
        let b = noprop::sample_u64_in(ctx, 0..1_000_000);
        let diff = Timestamp::from_micros(a).saturating_sub(Timestamp::from_micros(b));
        assert_eq!(
            diff,
            a.saturating_sub(b),
            "飽和減算の結果が u64 の飽和減算と一致しない"
        );
        Ok(())
    })?;
    Ok(())
}
