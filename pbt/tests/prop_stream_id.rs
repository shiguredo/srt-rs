//! SRT Stream ID のプロパティベーステスト

use noprop::TestResult;
use shiguredo_srt::stream_id::{AccessControl, AccessControlBuilder, StreamMode, StreamType};

/// 文字集合から指定した長さの ASCII 文字列を生成する
///
/// `min_len` 以上 `max_len` 以下の長さを一様に選び、各文字は `charset` から
/// 一様に選ぶ。移行前の実装の正規表現戦略と同じ生成範囲を、通常の
/// 制御フローで組み立てる。
fn sample_string_from_charset(
    ctx: &mut noprop::TestCaseContext,
    charset: &[u8],
    min_len: usize,
    max_len: usize,
) -> String {
    let len = noprop::sample_usize_in(ctx, min_len..=max_len);
    let mut s = String::new();
    for _ in 0..len {
        s.push(noprop::sample_choice(ctx, charset) as char);
    }
    s
}

/// StreamType を生成する
fn sample_stream_type(ctx: &mut noprop::TestCaseContext) -> StreamType {
    noprop::sample_choice(
        ctx,
        &[StreamType::Stream, StreamType::File, StreamType::Auth],
    )
}

/// StreamMode を生成する
fn sample_stream_mode(ctx: &mut noprop::TestCaseContext) -> StreamMode {
    noprop::sample_choice(
        ctx,
        &[
            StreamMode::Request,
            StreamMode::Publish,
            StreamMode::Bidirectional,
        ],
    )
}

/// キー/バリューに使える文字列を生成する
///
/// 英数字と `_`、`/`、`.`、`-` のみを使い、長さは 1 以上 32 以下とする。
/// カンマと等号は文字集合に含めないため、移行前の実装にあった除外
/// フィルタと同じ条件を生成の時点で満たす。
fn sample_key_value_string(ctx: &mut noprop::TestCaseContext) -> String {
    sample_string_from_charset(
        ctx,
        b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_/.-",
        1,
        32,
    )
}

/// StreamType の文字列化とパースのラウンドトリップが一致することを確認する
#[test]
fn prop_stream_type_as_str_from_str_roundtrip() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let stream_type = sample_stream_type(ctx);
        let s = stream_type.as_str();
        let parsed = StreamType::from_str(s);
        assert_eq!(
            parsed,
            Some(stream_type),
            "StreamType の文字列化とパースのラウンドトリップが一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// StreamMode の文字列化とパースのラウンドトリップが一致することを確認する
#[test]
fn prop_stream_mode_as_str_from_str_roundtrip() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let stream_mode = sample_stream_mode(ctx);
        let s = stream_mode.as_str();
        let parsed = StreamMode::from_str(s);
        assert_eq!(
            parsed,
            Some(stream_mode),
            "StreamMode の文字列化とパースのラウンドトリップが一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// StreamType として解釈できない文字列のパースが None になることを確認する
#[test]
fn prop_stream_type_from_str_invalid() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        // 有効な StreamType 名と一致しない文字列が得られるまで引き直す
        let s = noprop::sample_with_rejection(ctx, 64, |ctx| {
            let s = sample_string_from_charset(ctx, b"abcdefghijklmnopqrstuvwxyz", 1, 10);
            (s != "stream" && s != "file" && s != "auth").then_some(s)
        });
        let parsed = StreamType::from_str(&s);
        assert!(
            parsed.is_none(),
            "有効な StreamType 名ではない文字列のパースは None になる想定"
        );
        Ok(())
    })?;
    Ok(())
}

/// StreamMode として解釈できない文字列のパースが None になることを確認する
#[test]
fn prop_stream_mode_from_str_invalid() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        // 有効な StreamMode 名と一致しない文字列が得られるまで引き直す
        let s = noprop::sample_with_rejection(ctx, 64, |ctx| {
            let s = sample_string_from_charset(ctx, b"abcdefghijklmnopqrstuvwxyz", 1, 15);
            (s != "request" && s != "publish" && s != "bidirectional").then_some(s)
        });
        let parsed = StreamMode::from_str(&s);
        assert!(
            parsed.is_none(),
            "有効な StreamMode 名ではない文字列のパースは None になる想定"
        );
        Ok(())
    })?;
    Ok(())
}

/// AccessControl がエンコードとパースのラウンドトリップで元の値に戻ることを確認する
#[test]
fn prop_access_control_roundtrip() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        // 各フィールドは存在するかどうかを先に決め、存在する場合だけ値を生成する
        let user_name = if noprop::sample_bool(ctx) {
            Some(sample_key_value_string(ctx))
        } else {
            None
        };
        let resource_name = if noprop::sample_bool(ctx) {
            Some(sample_key_value_string(ctx))
        } else {
            None
        };
        let host_name = if noprop::sample_bool(ctx) {
            Some(sample_key_value_string(ctx))
        } else {
            None
        };
        let session_id = if noprop::sample_bool(ctx) {
            Some(sample_key_value_string(ctx))
        } else {
            None
        };
        let stream_type = sample_stream_type(ctx);
        let stream_mode = sample_stream_mode(ctx);

        let mut builder = AccessControlBuilder::new()
            .stream_type(stream_type)
            .stream_mode(stream_mode);
        if let Some(ref u) = user_name {
            builder = builder.user_name(u);
        }
        if let Some(ref r) = resource_name {
            builder = builder.resource_name(r);
        }
        if let Some(ref h) = host_name {
            builder = builder.host_name(h);
        }
        if let Some(ref s) = session_id {
            builder = builder.session_id(s);
        }

        let original = builder.build();
        let encoded = original.encode();

        // エンコード結果は必ず Access Control 構文のプレフィックスで始まる
        assert!(
            encoded.starts_with("#!::"),
            "エンコードした Stream ID は #!:: で始まる想定"
        );

        let parsed = AccessControl::parse(&encoded)
            .expect("エンコード済み Stream ID のパースは成功する想定");

        assert_eq!(
            parsed.user_name(),
            original.user_name(),
            "ユーザー名がラウンドトリップで一致しない"
        );
        assert_eq!(
            parsed.resource_name(),
            original.resource_name(),
            "リソース名がラウンドトリップで一致しない"
        );
        assert_eq!(
            parsed.host_name(),
            original.host_name(),
            "ホスト名がラウンドトリップで一致しない"
        );
        assert_eq!(
            parsed.session_id(),
            original.session_id(),
            "セッション ID がラウンドトリップで一致しない"
        );
        assert_eq!(
            parsed.stream_type(),
            original.stream_type(),
            "ストリームタイプがラウンドトリップで一致しない"
        );
        assert_eq!(
            parsed.stream_mode(),
            original.stream_mode(),
            "ストリームモードがラウンドトリップで一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// カスタムキーを持つ AccessControl がエンコードとパースのラウンドトリップで元の値に戻ることを確認する
#[test]
fn prop_access_control_with_custom_keys() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        // 標準キー (u, r, h, s, t, m) と衝突しないキーが得られるまで引き直す
        let custom_key = noprop::sample_with_rejection(ctx, 64, |ctx| {
            let key = sample_string_from_charset(ctx, b"abcdefghijklmnopqrstuvwxyz_", 1, 16);
            (key != "u" && key != "r" && key != "h" && key != "s" && key != "t" && key != "m")
                .then_some(key)
        });
        let custom_value = sample_key_value_string(ctx);

        let original = AccessControlBuilder::new()
            .custom(&custom_key, &custom_value)
            .build();

        let encoded = original.encode();
        let parsed = AccessControl::parse(&encoded)
            .expect("エンコード済み Stream ID のパースは成功する想定");

        assert_eq!(
            parsed.custom(&custom_key),
            Some(custom_value.as_str()),
            "カスタムキーの値がラウンドトリップで一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// Access Control のプレフィックスを持たない文字列のパースが None になることを確認する
#[test]
fn prop_access_control_parse_without_prefix() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        // 文字集合に # と ! を含まないため、生成される文字列は必ず #!:: で始まらない
        let s = sample_string_from_charset(
            ctx,
            b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_/.-",
            1,
            64,
        );
        let parsed = AccessControl::parse(&s);
        assert!(
            parsed.is_none(),
            "#!:: で始まらない文字列のパースは None になる想定"
        );
        Ok(())
    })?;
    Ok(())
}

/// Access Control のプレフィックスが正しくない文字列のパースが None になることを確認する
#[test]
fn prop_access_control_parse_with_invalid_prefix() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        // 4 文字の #!:: は長さ 1 以上 3 以下では生成できないが、元の実装と同じ
        // 条件であることを明示するために除外する
        let prefix = noprop::sample_with_rejection(ctx, 64, |ctx| {
            let prefix = sample_string_from_charset(ctx, b"#!:", 1, 3);
            (prefix != "#!::").then_some(prefix)
        });
        let content = sample_string_from_charset(
            ctx,
            b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_=,",
            1,
            32,
        );

        let input = format!("{prefix}{content}");
        let parsed = AccessControl::parse(&input);
        assert!(
            parsed.is_none(),
            "#!:: 以外のプレフィックスで始まる文字列のパースは None になる想定"
        );
        Ok(())
    })?;
    Ok(())
}
