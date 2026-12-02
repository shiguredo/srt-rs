//! SRT 暗号化のプロパティベーステスト

use noprop::{TestCaseContext, TestResult};
use shiguredo_srt::crypto::{CryptoContext, KeyFlag, KeyLength, KmRefreshState};

/// 決め打ちの SEK (Stream Encrypting Key) を生成する
///
/// 暗号化コンテキストの生成には鍵素材が必要だが、このファイルの関心は
/// 暗号化・復号化の振る舞いなので、内容は固定値でよい。
fn generate_sek(key_length: KeyLength) -> Vec<u8> {
    vec![0x42u8; key_length.len()]
}

/// テスト用のパスフレーズを生成する
///
/// 文字種は英数字 62 種類、長さは 10 文字以上 32 文字以下とする。
fn sample_passphrase(ctx: &mut TestCaseContext) -> String {
    // 長さを 10..=32 の範囲で決める
    let len = noprop::sample_usize_in(ctx, 10..=32);
    // 各文字は英数字から一様に選ぶ
    (0..len)
        .map(|_| {
            noprop::sample_choice(
                ctx,
                b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789",
            ) as char
        })
        .collect()
}

/// 2 つの鍵長 (AES-128 / AES-256) を等確率で生成する
fn sample_key_length(ctx: &mut TestCaseContext) -> KeyLength {
    match noprop::sample_weighted_index(ctx, &[1, 1]) {
        0 => KeyLength::Aes128,
        _ => KeyLength::Aes256,
    }
}

/// 任意長のバイト列を生成する
///
/// 長さは `min_len` 以上 `max_len` 未満 (上限は排他的) とする。
fn sample_payload(ctx: &mut TestCaseContext, min_len: usize, max_len: usize) -> Vec<u8> {
    let len = noprop::sample_usize_in(ctx, min_len..max_len);
    noprop::sample_bytes_vec(ctx, len)
}

/// すべてのバイトが 1 以上 255 以下である任意長のバイト列を生成する
///
/// 長さは `min_len` 以上 `max_len` 未満 (上限は排他的) とする。
fn sample_nonzero_payload(ctx: &mut TestCaseContext, min_len: usize, max_len: usize) -> Vec<u8> {
    let len = noprop::sample_usize_in(ctx, min_len..max_len);
    (0..len)
        .map(|_| noprop::sample_u8_in(ctx, 1..=255))
        .collect()
}

/// 暗号化したデータを同じパケットインデックスで復号化すると元のデータに戻ることを確認する
#[test]
fn prop_encrypt_decrypt_roundtrip() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let passphrase = sample_passphrase(ctx);
        let key_length = sample_key_length(ctx);
        let salt = noprop::sample_bytes::<16>(ctx);
        // ペイロード長は 16 以上 1400 未満
        let payload_data = sample_payload(ctx, 16, 1400);
        let packet_index = noprop::sample_u32_in(ctx, 0..1_000_000);
        let sek = generate_sek(key_length);
        let mut sender = CryptoContext::new_sender(&passphrase, key_length, salt, &sek)
            .expect("送信側コンテキストの生成は成功する想定");

        // 暗号化
        let mut encrypted = payload_data.clone();
        let key_flag = sender
            .encrypt(packet_index, &mut encrypted)
            .expect("暗号化は成功する想定");

        // 受信側のコンテキストを作成
        let wrapped_sek = sender
            .wrap_sek(key_flag)
            .expect("SEK のラップは成功する想定");
        let receiver = CryptoContext::new_receiver(
            &passphrase,
            *sender.salt(),
            &wrapped_sek,
            key_flag,
            key_length,
        )
        .expect("受信側コンテキストの生成は成功する想定");

        // 復号化
        let mut decrypted = encrypted.clone();
        receiver
            .decrypt(packet_index, key_flag, &mut decrypted)
            .expect("復号化は成功する想定");

        assert_eq!(
            payload_data, decrypted,
            "復号化したデータが元のデータと一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// 暗号化するとデータが必ず変化することを確認する
#[test]
fn prop_encrypt_changes_data() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let passphrase = sample_passphrase(ctx);
        let key_length = sample_key_length(ctx);
        let salt = noprop::sample_bytes::<16>(ctx);
        // ペイロード長は 16 以上 1400 未満、各バイトは 1 以上 255 以下
        let payload_data = sample_nonzero_payload(ctx, 16, 1400);
        let packet_index = noprop::sample_u32_in(ctx, 0..1_000_000);
        let sek = generate_sek(key_length);
        let mut ctx_encrypt = CryptoContext::new_sender(&passphrase, key_length, salt, &sek)
            .expect("コンテキストの生成は成功する想定");

        let mut encrypted = payload_data.clone();
        ctx_encrypt
            .encrypt(packet_index, &mut encrypted)
            .expect("暗号化は成功する想定");

        // 暗号化後のデータは元のデータと異なるはず
        assert_ne!(
            payload_data, encrypted,
            "暗号化後のデータが元のデータと一致してしまった"
        );
        Ok(())
    })?;
    Ok(())
}

/// 同じ鍵でもパケットインデックスが異なれば暗号文が異なることを確認する
#[test]
fn prop_different_packet_index_produces_different_ciphertext() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let passphrase = sample_passphrase(ctx);
        let key_length = sample_key_length(ctx);
        let salt = noprop::sample_bytes::<16>(ctx);
        // ペイロード長は 16 以上 1400 未満
        let payload_data = sample_payload(ctx, 16, 1400);
        // 2 つのパケットインデックスは重ならない範囲から選ぶ
        let packet_index1 = noprop::sample_u32_in(ctx, 0..500_000);
        let packet_index2 = noprop::sample_u32_in(ctx, 500_001..1_000_000);
        let sek = generate_sek(key_length);
        let mut ctx_encrypt = CryptoContext::new_sender(&passphrase, key_length, salt, &sek)
            .expect("コンテキストの生成は成功する想定");

        let mut encrypted1 = payload_data.clone();
        ctx_encrypt
            .encrypt(packet_index1, &mut encrypted1)
            .expect("暗号化は成功する想定");

        let mut encrypted2 = payload_data.clone();
        ctx_encrypt
            .encrypt(packet_index2, &mut encrypted2)
            .expect("暗号化は成功する想定");

        // 異なるパケットインデックスでは異なる暗号文になるはず
        assert_ne!(
            encrypted1, encrypted2,
            "パケットインデックスが異なるのに暗号文が一致してしまった"
        );
        Ok(())
    })?;
    Ok(())
}

/// salt の下位 2 バイトが暗号文に影響しないことを確認する
#[test]
fn prop_salt_low_bytes_do_not_affect_ciphertext() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let passphrase = sample_passphrase(ctx);
        let key_length = sample_key_length(ctx);
        // salt の上位 14 バイトと下位 4 バイトを別々に生成する
        let salt_high = noprop::sample_bytes::<14>(ctx);
        let low1 = noprop::sample_u8(ctx);
        let low2 = noprop::sample_u8(ctx);
        let low3 = noprop::sample_u8(ctx);
        let low4 = noprop::sample_u8(ctx);
        // ペイロード長は 16 以上 1400 未満
        let payload_data = sample_payload(ctx, 16, 1400);
        let packet_index = noprop::sample_u32_in(ctx, 0..1_000_000);

        // カウンタブロックの bytes 14-15 (block counter 領域) は IV に影響しないため、
        // salt の下位 2 バイト (bytes 14-15) だけを変えても暗号文は一致するはず。
        // self-roundtrip では検出できない「Salt 下位 2 バイト残留」を、encrypt_payload の
        // 内部実装を参照せず外部観測の不変性として検証する。これは KAT が循環的にしか
        // 検証できない bytes 14-15 のゼロ化を、外部観測で独立に裏取りするものである
        // (XOR 位置そのものの検証は担わない。tests/test_crypto.rs のモジュールコメント参照)。
        let mut salt1 = [0u8; 16];
        salt1[..14].copy_from_slice(&salt_high);
        salt1[14] = low1;
        salt1[15] = low2;
        let mut salt2 = salt1;
        salt2[14] = low3;
        salt2[15] = low4;

        let sek = generate_sek(key_length);
        let mut ctx1 = CryptoContext::new_sender(&passphrase, key_length, salt1, &sek)
            .expect("コンテキストの生成は成功する想定");
        let mut ctx2 = CryptoContext::new_sender(&passphrase, key_length, salt2, &sek)
            .expect("コンテキストの生成は成功する想定");

        let mut encrypted1 = payload_data.clone();
        ctx1.encrypt(packet_index, &mut encrypted1)
            .expect("暗号化は成功する想定");
        let mut encrypted2 = payload_data.clone();
        ctx2.encrypt(packet_index, &mut encrypted2)
            .expect("暗号化は成功する想定");

        // salt の bytes 14-15 のみ異なる 2 つのコンテキストで暗号文が一致する
        assert_eq!(
            encrypted1, encrypted2,
            "salt の下位 2 バイトだけが異なるのに暗号文が一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// SEK のラップとアンラップのラウンドトリップを確認する
#[test]
fn prop_sek_wrap_unwrap_roundtrip() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let passphrase = sample_passphrase(ctx);
        let key_length = sample_key_length(ctx);
        let salt = noprop::sample_bytes::<16>(ctx);
        let sek = generate_sek(key_length);
        let sender = CryptoContext::new_sender(&passphrase, key_length, salt, &sek)
            .expect("送信側コンテキストの生成は成功する想定");

        // SEK のラップとアンラップ
        let key_flag = sender.current_key();
        let wrapped = sender
            .wrap_sek(key_flag)
            .expect("SEK のラップは成功する想定");

        // 受信側でアンラップ
        let receiver = CryptoContext::new_receiver(
            &passphrase,
            *sender.salt(),
            &wrapped,
            key_flag,
            key_length,
        );

        assert!(
            receiver.is_ok(),
            "正しいパスフレーズと SEK で受信側コンテキストを生成できない"
        );
        Ok(())
    })?;
    Ok(())
}

/// 鍵長のラウンドトリップを確認する
#[test]
fn prop_key_length_roundtrip() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        // 有効な鍵長 (16 / 32 バイト) を等確率で選ぶ
        let key_len = match noprop::sample_weighted_index(ctx, &[1, 1]) {
            0 => 16usize,
            _ => 32usize,
        };
        let key_length = KeyLength::from_len(key_len).expect("有効な鍵長から取得できる想定");
        assert_eq!(
            key_length.len(),
            key_len,
            "鍵長のラウンドトリップが一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// 有効な KK フィールド値からキーフラグを取得できることを確認する
#[test]
fn prop_key_flag_from_kk_field_valid() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        // 有効な KK フィールド値 (0b01 / 0b10) を等確率で選ぶ
        let value = match noprop::sample_weighted_index(ctx, &[1, 1]) {
            0 => 0b01u8,
            _ => 0b10u8,
        };
        let key_flag = KeyFlag::from_kk_field(value);
        assert!(
            key_flag.is_some(),
            "有効な KK フィールド値からキーフラグを取得できない"
        );
        let flag = key_flag.expect("キーフラグは Some になる想定");
        assert_eq!(
            flag.to_kk_field(),
            value,
            "KK フィールド値のラウンドトリップが一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// 無効な KK フィールド値からキーフラグを取得できないことを確認する
#[test]
fn prop_key_flag_from_kk_field_invalid() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        // 無効な KK フィールド値 (0b00 / 0b11) を等確率で選ぶ
        let value = match noprop::sample_weighted_index(ctx, &[1, 1]) {
            0 => 0b00u8,
            _ => 0b11u8,
        };
        let key_flag = KeyFlag::from_kk_field(value);
        assert!(
            key_flag.is_none(),
            "無効な KK フィールド値からキーフラグが取得できてしまった"
        );
        Ok(())
    })?;
    Ok(())
}

/// KK フィールドの上位ビットがあっても下位 2 ビットで判定されることを確認する
#[test]
fn prop_key_flag_from_kk_field_with_upper_bits() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        // 上位ビットがあっても下位 2 ビットで判定される
        // 下位 2 ビットには干渉しないように上位 6 ビットのみ設定
        let upper_nibble = noprop::sample_u8_in(ctx, 0..=15);
        // 有効な下位 2 ビット (0b01 / 0b10) を等確率で選ぶ
        let lower_bits = match noprop::sample_weighted_index(ctx, &[1, 1]) {
            0 => 0b01u8,
            _ => 0b10u8,
        };
        let value = (upper_nibble << 2) | lower_bits;
        let key_flag = KeyFlag::from_kk_field(value);
        assert!(
            key_flag.is_some(),
            "上位ビット付きの有効な KK フィールド値からキーフラグを取得できない"
        );
        let flag = key_flag.expect("キーフラグは Some になる想定");
        assert_eq!(
            flag.to_kk_field(),
            lower_bits,
            "上位ビットを除いた KK フィールド値が一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// KeyFlag::other が反対の鍵フラグを返し、2 回適用すると元に戻ることを確認する
#[test]
fn prop_key_flag_other_is_inverse() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    // このプロパティは乱数入力を持たないため、ケース数だけを揃えて
    // 同じアサーションを実行する (固定の不変条件の確認)。
    noprop::Runner::new(seed).run(100, |_ctx| {
        assert_eq!(
            KeyFlag::Even.other(),
            KeyFlag::Odd,
            "偶数鍵の反対が奇数鍵にならない"
        );
        assert_eq!(
            KeyFlag::Odd.other(),
            KeyFlag::Even,
            "奇数鍵の反対が偶数鍵にならない"
        );
        assert_eq!(
            KeyFlag::Even.other().other(),
            KeyFlag::Even,
            "偶数鍵に other を 2 回適用しても偶数鍵に戻らない"
        );
        assert_eq!(
            KeyFlag::Odd.other().other(),
            KeyFlag::Odd,
            "奇数鍵に other を 2 回適用しても奇数鍵に戻らない"
        );
        Ok(())
    })?;
    Ok(())
}

/// 有効な Encryption Field 値から鍵長を取得できることを確認する
#[test]
fn prop_key_length_from_encryption_field_valid() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        // 有効な Encryption Field 値 (2 / 4) を等確率で選ぶ
        let value = match noprop::sample_weighted_index(ctx, &[1, 1]) {
            0 => 2u16,
            _ => 4u16,
        };
        let key_length = KeyLength::from_encryption_field(value);
        assert!(
            key_length.is_some(),
            "有効な Encryption Field 値から鍵長を取得できない"
        );
        let kl = key_length.expect("鍵長は Some になる想定");
        assert_eq!(
            kl.to_encryption_field(),
            value,
            "Encryption Field 値のラウンドトリップが一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// 無効な Encryption Field 値から鍵長を取得できないことを確認する
#[test]
fn prop_key_length_from_encryption_field_invalid() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        // 2 つの無効範囲 (0..2 と 5..100) を等確率で選ぶ
        let value = match noprop::sample_weighted_index(ctx, &[1, 1]) {
            0 => noprop::sample_u16_in(ctx, 0..2),
            _ => noprop::sample_u16_in(ctx, 5..100),
        };
        let key_length = KeyLength::from_encryption_field(value);
        assert!(
            key_length.is_none(),
            "無効な Encryption Field 値から鍵長が取得できてしまった"
        );
        Ok(())
    })?;
    Ok(())
}

/// 無効な鍵長から KeyLength を取得できないことを確認する
#[test]
fn prop_key_length_from_len_invalid() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        // 16 / 32 以外の代表的な長さを一様に選ぶ
        let lens = [
            0usize, 1, 8, 15, 17, 18, 23, 24, 25, 26, 31, 33, 48, 64, 100,
        ];
        let len = noprop::sample_choice(ctx, &lens);
        let key_length = KeyLength::from_len(len);
        assert!(
            key_length.is_none(),
            "無効な鍵長から KeyLength が取得できてしまった"
        );
        Ok(())
    })?;
    Ok(())
}

/// 間違ったパスフレーズでは SEK のアンラップに失敗することを確認する
#[test]
fn prop_wrong_passphrase_fails_unwrap() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        // 2 つのパスフレーズが異なるまで引き直す (元の assume 相当)
        let (passphrase1, passphrase2) = noprop::sample_with_rejection(ctx, 16, |ctx| {
            let passphrase1 = sample_passphrase(ctx);
            let passphrase2 = sample_passphrase(ctx);
            (passphrase1 != passphrase2).then_some((passphrase1, passphrase2))
        });

        let key_length = sample_key_length(ctx);
        let salt = noprop::sample_bytes::<16>(ctx);
        let sek = generate_sek(key_length);
        let sender = CryptoContext::new_sender(&passphrase1, key_length, salt, &sek)
            .expect("送信側コンテキストの生成は成功する想定");
        let key_flag = sender.current_key();
        let wrapped_sek = sender
            .wrap_sek(key_flag)
            .expect("SEK のラップは成功する想定");

        // 間違ったパスフレーズでアンラップに失敗する
        let receiver_result = CryptoContext::new_receiver(
            &passphrase2,
            *sender.salt(),
            &wrapped_sek,
            key_flag,
            key_length,
        );

        assert!(
            receiver_result.is_err(),
            "異なるパスフレーズで SEK のアンラップが成功してしまった"
        );
        Ok(())
    })?;
    Ok(())
}

/// KM Refresh の完全なライフサイクルを確認する
#[test]
fn prop_km_refresh_full_lifecycle() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let passphrase = sample_passphrase(ctx);
        let key_length = sample_key_length(ctx);
        let salt = noprop::sample_bytes::<16>(ctx);
        let sek = generate_sek(key_length);
        let mut crypto = CryptoContext::new_sender(&passphrase, key_length, salt, &sek)
            .expect("コンテキストの生成は成功する想定");

        // 初期状態
        assert_eq!(
            crypto.km_refresh_state(),
            KmRefreshState::Idle,
            "初期状態が Idle でない"
        );
        assert_eq!(
            crypto.current_key(),
            KeyFlag::Even,
            "初期状態の鍵が偶数鍵でない"
        );
        assert!(
            !crypto.should_pre_announce(),
            "初期状態で事前通知が必要になっている"
        );
        assert!(
            !crypto.should_switch_key(),
            "初期状態で鍵切り替えが必要になっている"
        );
        assert!(
            !crypto.should_decommission_old_key(),
            "初期状態で古い鍵の廃棄が必要になっている"
        );

        // 事前通知開始
        let new_sek = generate_sek(key_length);
        let (new_key, wrapped) = crypto
            .start_pre_announce(&new_sek)
            .expect("事前通知の開始は成功する想定");
        assert_eq!(
            new_key,
            KeyFlag::Odd,
            "事前通知で生成された鍵が奇数鍵でない"
        );
        assert!(
            !wrapped.is_empty(),
            "事前通知で生成されたラップ済み SEK が空"
        );
        assert_eq!(
            crypto.km_refresh_state(),
            KmRefreshState::PreAnnounce,
            "事前通知後の状態が PreAnnounce でない"
        );
        assert_eq!(
            crypto.current_key(),
            KeyFlag::Even,
            "事前通知後の鍵が偶数鍵でない"
        );

        // 鍵切り替え
        crypto.switch_key();
        assert_eq!(
            crypto.current_key(),
            KeyFlag::Odd,
            "鍵切り替え後の鍵が奇数鍵でない"
        );
        assert_eq!(
            crypto.km_refresh_state(),
            KmRefreshState::PostAnnounce,
            "鍵切り替え後の状態が PostAnnounce でない"
        );

        // 古い鍵の廃棄
        crypto.decommission_old_key();
        assert_eq!(
            crypto.km_refresh_state(),
            KmRefreshState::Idle,
            "古い鍵の廃棄後の状態が Idle でない"
        );

        // 2 回目のサイクル
        let new_sek2 = generate_sek(key_length);
        let (new_key2, _) = crypto
            .start_pre_announce(&new_sek2)
            .expect("事前通知の開始は成功する想定");
        assert_eq!(
            new_key2,
            KeyFlag::Even,
            "2 回目のサイクルで生成された鍵が偶数鍵でない"
        );
        crypto.switch_key();
        assert_eq!(
            crypto.current_key(),
            KeyFlag::Even,
            "2 回目のサイクルの鍵切り替え後の鍵が偶数鍵でない"
        );
        Ok(())
    })?;
    Ok(())
}

/// update_sek で受信側の鍵を更新すると新しい鍵で復号化できることを確認する
#[test]
fn prop_update_sek_changes_decryption() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let passphrase = sample_passphrase(ctx);
        let key_length = sample_key_length(ctx);
        let salt = noprop::sample_bytes::<16>(ctx);
        // ペイロード長は 16 以上 256 未満
        let payload_data = sample_payload(ctx, 16, 256);
        let packet_index = noprop::sample_u32_in(ctx, 0..1_000_000);
        let sek = generate_sek(key_length);
        let mut sender = CryptoContext::new_sender(&passphrase, key_length, salt, &sek)
            .expect("送信側コンテキストの生成は成功する想定");

        let mut encrypted = payload_data.clone();
        let key_flag = sender
            .encrypt(packet_index, &mut encrypted)
            .expect("暗号化は成功する想定");

        let wrapped_sek = sender
            .wrap_sek(key_flag)
            .expect("SEK のラップは成功する想定");
        let mut receiver = CryptoContext::new_receiver(
            &passphrase,
            *sender.salt(),
            &wrapped_sek,
            key_flag,
            key_length,
        )
        .expect("受信側コンテキストの生成は成功する想定");

        // 送信側で新しいキーを生成
        let new_sek = generate_sek(key_length);
        let (new_key_flag, new_wrapped_sek) = sender
            .start_pre_announce(&new_sek)
            .expect("事前通知の開始は成功する想定");

        // 受信側で SEK を更新
        receiver
            .update_sek(&new_wrapped_sek, new_key_flag)
            .expect("SEK の更新は成功する想定");
        assert_eq!(
            receiver.current_key(),
            new_key_flag,
            "SEK 更新後の鍵フラグが新しい鍵フラグと一致しない"
        );

        // 新しいキーで暗号化
        sender.switch_key();
        let mut encrypted2 = payload_data.clone();
        let key_flag2 = sender
            .encrypt(packet_index + 1, &mut encrypted2)
            .expect("暗号化は成功する想定");
        assert_eq!(
            key_flag2, new_key_flag,
            "鍵切り替え後の暗号化で返る鍵フラグが新しい鍵フラグと一致しない"
        );

        let mut decrypted2 = encrypted2.clone();
        receiver
            .decrypt(packet_index + 1, key_flag2, &mut decrypted2)
            .expect("復号化は成功する想定");
        assert_eq!(
            payload_data, decrypted2,
            "新しい鍵で復号化したデータが元のデータと一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// 空のペイロードを暗号化しても成功し、データが空のままであることを確認する
#[test]
fn prop_encrypt_empty_payload() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let passphrase = sample_passphrase(ctx);
        let key_length = sample_key_length(ctx);
        let salt = noprop::sample_bytes::<16>(ctx);
        let packet_index = noprop::sample_u32_in(ctx, 0..1_000_000);
        let sek = generate_sek(key_length);
        let mut ctx_encrypt = CryptoContext::new_sender(&passphrase, key_length, salt, &sek)
            .expect("コンテキストの生成は成功する想定");

        let mut empty_payload: Vec<u8> = vec![];
        let result = ctx_encrypt.encrypt(packet_index, &mut empty_payload);
        assert!(result.is_ok(), "空のペイロードの暗号化が失敗した");
        assert!(
            empty_payload.is_empty(),
            "空のペイロードの暗号化後にデータが空でない"
        );
        Ok(())
    })?;
    Ok(())
}

/// 事前通知なしで switch_key を呼んでも鍵と状態が変化しないことを確認する
#[test]
fn prop_switch_key_without_pre_announce() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let passphrase = sample_passphrase(ctx);
        let key_length = sample_key_length(ctx);
        let salt = noprop::sample_bytes::<16>(ctx);
        let sek = generate_sek(key_length);
        let mut crypto = CryptoContext::new_sender(&passphrase, key_length, salt, &sek)
            .expect("コンテキストの生成は成功する想定");

        let original_key = crypto.current_key();

        crypto.switch_key();

        assert_eq!(
            crypto.current_key(),
            original_key,
            "事前通知なしの鍵切り替えで鍵が変化してしまった"
        );
        assert_eq!(
            crypto.km_refresh_state(),
            KmRefreshState::Idle,
            "事前通知なしの鍵切り替えで状態が Idle でなくなった"
        );
        Ok(())
    })?;
    Ok(())
}

/// CTR モードでは同じ鍵でもパケットインデックスごとに IV が変わることを確認する
#[test]
fn prop_ctr_mode_different_iv_per_packet() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let passphrase = sample_passphrase(ctx);
        let key_length = sample_key_length(ctx);
        let salt = noprop::sample_bytes::<16>(ctx);
        // ペイロード長は 32 以上 256 未満
        let payload_data = sample_payload(ctx, 32, 256);
        let sek = generate_sek(key_length);
        let mut ctx_encrypt = CryptoContext::new_sender(&passphrase, key_length, salt, &sek)
            .expect("コンテキストの生成は成功する想定");

        let mut encrypted0 = payload_data.clone();
        ctx_encrypt
            .encrypt(0, &mut encrypted0)
            .expect("暗号化は成功する想定");

        let mut encrypted1 = payload_data.clone();
        ctx_encrypt
            .encrypt(1, &mut encrypted1)
            .expect("暗号化は成功する想定");

        // CTR モードでは IV が異なれば暗号文も異なる
        assert_ne!(
            encrypted0, encrypted1,
            "パケットインデックス 0 と 1 で暗号文が一致してしまった"
        );
        Ok(())
    })?;
    Ok(())
}

/// パケットインデックスがラップアラウンドしても暗号化と復号化が往復することを確認する
#[test]
fn prop_packet_index_wraparound() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let passphrase = sample_passphrase(ctx);
        let key_length = sample_key_length(ctx);
        let salt = noprop::sample_bytes::<16>(ctx);
        // ペイロード長は 16 以上 256 未満
        let payload_data = sample_payload(ctx, 16, 256);
        let sek = generate_sek(key_length);
        let mut sender = CryptoContext::new_sender(&passphrase, key_length, salt, &sek)
            .expect("送信側コンテキストの生成は成功する想定");
        let key_flag = sender.current_key();
        let wrapped_sek = sender
            .wrap_sek(key_flag)
            .expect("SEK のラップは成功する想定");
        let receiver = CryptoContext::new_receiver(
            &passphrase,
            *sender.salt(),
            &wrapped_sek,
            key_flag,
            key_length,
        )
        .expect("受信側コンテキストの生成は成功する想定");

        // u32::MAX 付近のパケットインデックス
        let indices = [u32::MAX - 1, u32::MAX, 0, 1];
        for &idx in &indices {
            let mut encrypted = payload_data.clone();
            sender
                .encrypt(idx, &mut encrypted)
                .expect("暗号化は成功する想定");

            let mut decrypted = encrypted.clone();
            receiver
                .decrypt(idx, key_flag, &mut decrypted)
                .expect("復号化は成功する想定");
            assert_eq!(
                payload_data, decrypted,
                "ラップアラウンド付近のパケットインデックスで復号化したデータが元のデータと一致しない"
            );
        }
        Ok(())
    })?;
    Ok(())
}
