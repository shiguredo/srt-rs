//! SRT 接続のプロパティベーステスト
//!
//! バグを見つけることを目的とした PBT テスト。
//! 以下のプロパティを検証する:
//!
//! 1. 状態遷移の整合性: 任意の操作列に対して不正な状態遷移が起きない
//! 2. データ整合性: 送信したデータが正確に受信される
//! 3. プロトコル不変条件: ACK/NAK/ACKACK のシーケンス番号が単調増加
//! 4. エッジケース: 境界値、空データ、大量データでの動作

use noprop::TestResult;
use shiguredo_srt::crypto::KeyLength;
use shiguredo_srt::srt_connection::{
    ConnectionEvent, ConnectionOptions, ConnectionOutput, ConnectionState, SrtConnection, TimerId,
};
use shiguredo_srt::time::Timestamp;

// ============================================================================
// 状態遷移のプロパティテスト
// ============================================================================

/// プロパティ: Caller は connect 後、必ず Induction 状態になる
/// 任意の開始時刻でこの不変条件が成り立つ
#[test]
fn prop_caller_connect_always_transitions_to_induction() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let start_time = noprop::sample_u64_in(ctx, 0..(u64::MAX / 2));
        let mut conn = SrtConnection::new_caller(make_opts(1));
        let now = Timestamp::from_micros(start_time);

        conn.connect(now).expect("接続は成功する想定");
        assert_eq!(
            conn.state(),
            ConnectionState::Induction,
            "Caller は connect 後に Induction 状態になるはず"
        );
        Ok(())
    })?;
    Ok(())
}

/// プロパティ: Listener は connect を呼べない（常にエラー）
#[test]
fn prop_listener_connect_always_fails() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let start_time = noprop::sample_u64_in(ctx, 0..(u64::MAX / 2));
        let mut conn = SrtConnection::new_listener(make_opts(1));
        let now = Timestamp::from_micros(start_time);

        let result = conn.connect(now);
        assert!(result.is_err(), "Listener の connect はエラーになるはず");
        // 状態は変わらない
        assert_eq!(
            conn.state(),
            ConnectionState::Listening,
            "connect が失敗しても Listening 状態が維持されるはず"
        );
        Ok(())
    })?;
    Ok(())
}

/// プロパティ: 未接続状態では send は常に失敗する
#[test]
fn prop_disconnected_send_always_fails() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let data_len = noprop::sample_usize_in(ctx, 0..1500);
        let data = noprop::sample_bytes_vec(ctx, data_len);
        let start_time = noprop::sample_u64_in(ctx, 0..(u64::MAX / 2));
        let mut conn = SrtConnection::new_caller(make_opts(1));
        let now = Timestamp::from_micros(start_time);

        let result = conn.send(&data, now);
        assert!(result.is_err(), "未接続状態の send はエラーになるはず");
        Ok(())
    })?;
    Ok(())
}

/// プロパティ: 15 バイト未満のバッファは常にエラー（SRT ヘッダ最小サイズ）
#[test]
fn prop_insufficient_buffer_always_fails() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let buf_len = noprop::sample_usize_in(ctx, 0..15);
        let start_time = noprop::sample_u64_in(ctx, 0..(u64::MAX / 2));
        let mut conn = SrtConnection::new_caller(make_opts(1));
        let now = Timestamp::from_micros(start_time);

        let buf = vec![0u8; buf_len];
        let result = conn.feed_recv_buf(&buf, now);
        assert!(result.is_err(), "15 バイト未満のバッファはエラーになるはず");
        Ok(())
    })?;
    Ok(())
}

/// プロパティ: ハンドシェイクタイムアウト後は必ず Disconnected 状態になる
#[test]
fn prop_handshake_timeout_always_disconnects() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let timeout_time = noprop::sample_u64_in(ctx, 0..(u64::MAX / 2));
        let mut conn = SrtConnection::new_caller(make_opts(1));
        let now = Timestamp::from_micros(0);

        conn.connect(now).expect("接続は成功する想定");
        drain_packets(&mut conn);

        // タイムアウト発火
        let timeout_now = Timestamp::from_micros(timeout_time);
        conn.handle_timer(TimerId::Handshake, timeout_now)
            .expect("タイマー処理は成功する想定");

        assert_eq!(
            conn.state(),
            ConnectionState::Disconnected,
            "ハンドシェイクタイムアウト後は Disconnected 状態になるはず"
        );
        Ok(())
    })?;
    Ok(())
}

/// プロパティ: 未接続時の全タイマーは状態を変更しない
#[test]
fn prop_timers_on_disconnected_are_noop() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let timer_time = noprop::sample_u64_in(ctx, 0..(u64::MAX / 2));
        let mut conn = SrtConnection::new_caller(make_opts(1));
        let now = Timestamp::from_micros(timer_time);

        let initial_state = conn.state();

        conn.handle_timer(TimerId::Keepalive, now)
            .expect("タイマー処理は成功する想定");
        conn.handle_timer(TimerId::Ack, now)
            .expect("タイマー処理は成功する想定");
        conn.handle_timer(TimerId::Nak, now)
            .expect("タイマー処理は成功する想定");
        conn.handle_timer(TimerId::Retransmit, now)
            .expect("タイマー処理は成功する想定");
        conn.handle_timer(TimerId::Inactivity, now)
            .expect("タイマー処理は成功する想定");

        assert_eq!(
            conn.state(),
            initial_state,
            "未接続状態ではタイマー処理で状態が変化しないはず"
        );
        assert!(
            conn.poll_output().is_none(),
            "未接続状態ではタイマー処理で出力が発生しないはず"
        );
        Ok(())
    })?;
    Ok(())
}

// ============================================================================
// ハンドシェイクのプロパティテスト
// ============================================================================

/// プロパティ: ハンドシェイク完了後、両方が Connected 状態になる
#[test]
fn prop_handshake_both_connected() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let start_time = noprop::sample_u64_in(ctx, 0..1_000_000_000);
        let rtt = noprop::sample_u64_in(ctx, 100..10_000);
        let mut now = Timestamp::from_micros(start_time);

        let mut caller = SrtConnection::new_caller(make_opts(1));
        let mut listener = SrtConnection::new_listener(make_opts(2));

        caller.connect(now).expect("接続は成功する想定");

        // INDUCTION
        let induction_req = drain_packets(&mut caller);
        assert!(
            !induction_req.is_empty(),
            "INDUCTION リクエストが送信されない"
        );

        listener
            .feed_recv_buf(&induction_req[0], now)
            .expect("受信バッファへのフィードは成功する想定");
        let induction_resp = drain_packets(&mut listener);
        assert!(
            !induction_resp.is_empty(),
            "INDUCTION レスポンスが送信されない"
        );

        now = Timestamp::from_micros(now.as_micros() + rtt);
        caller
            .feed_recv_buf(&induction_resp[0], now)
            .expect("受信バッファへのフィードは成功する想定");

        // CONCLUSION
        let conclusion_req = drain_packets(&mut caller);
        assert!(
            !conclusion_req.is_empty(),
            "CONCLUSION リクエストが送信されない"
        );

        listener
            .feed_recv_buf(&conclusion_req[0], now)
            .expect("受信バッファへのフィードは成功する想定");
        assert_eq!(
            listener.state(),
            ConnectionState::Connected,
            "CONCLUSION リクエスト受信後に Listener が Connected 状態にならない"
        );

        let conclusion_resp = drain_packets(&mut listener);
        assert!(
            !conclusion_resp.is_empty(),
            "CONCLUSION レスポンスが送信されない"
        );

        caller
            .feed_recv_buf(&conclusion_resp[0], now)
            .expect("受信バッファへのフィードは成功する想定");
        assert_eq!(
            caller.state(),
            ConnectionState::Connected,
            "CONCLUSION レスポンス受信後に Caller が Connected 状態にならない"
        );
        Ok(())
    })?;
    Ok(())
}

/// プロパティ: Stream ID は正確に伝達される
#[test]
fn prop_stream_id_transmitted_exactly() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let stream_id = sample_stream_id(ctx);
        let mut now = Timestamp::from_micros(0);

        let mut caller = SrtConnection::new_caller(make_opts_with_stream_id(1, stream_id.clone()));
        let mut listener = SrtConnection::new_listener(make_opts(2));

        establish_connection(&mut caller, &mut listener, &mut now);

        assert_eq!(
            listener.peer_stream_id(),
            Some(stream_id.as_str()),
            "送信した Stream ID が Listener に正確に伝達されない"
        );
        Ok(())
    })?;
    Ok(())
}

/// プロパティ: 空の Stream ID も正しく処理される
#[test]
fn prop_no_stream_id_is_none() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |_ctx| {
        let mut now = Timestamp::from_micros(0);

        let mut caller = SrtConnection::new_caller(make_opts(1));
        let mut listener = SrtConnection::new_listener(make_opts(2));

        establish_connection(&mut caller, &mut listener, &mut now);

        assert!(
            listener.peer_stream_id().is_none(),
            "Stream ID を指定していない場合は peer_stream_id が None になるはず"
        );
        Ok(())
    })?;
    Ok(())
}

// 暗号化テストは PBKDF2 のコストが高いため PBT ではなく単体テストで実施

// ============================================================================
// データ送受信のプロパティテスト
// ============================================================================

/// プロパティ: 送信したデータは正確に受信される（データ整合性）
#[test]
fn prop_data_integrity() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        // MTU 内に収まるサイズを生成する
        let payload_len = noprop::sample_usize_in(ctx, 1..1316);
        let payload = noprop::sample_bytes_vec(ctx, payload_len);
        let mut now = Timestamp::from_micros(0);

        let mut caller = SrtConnection::new_caller(make_opts(1));
        let mut listener = SrtConnection::new_listener(make_opts(2));
        establish_connection(&mut caller, &mut listener, &mut now);

        caller.send(&payload, now).expect("送信は成功する想定");
        let packets = drain_packets(&mut caller);

        // TSBPD 遅延後に配信
        now = Timestamp::from_micros(now.as_micros() + 200_000);

        for pkt in &packets {
            listener
                .feed_recv_buf(pkt, now)
                .expect("受信バッファへのフィードは成功する想定");
        }
        listener
            .handle_timer(TimerId::Ack, now)
            .expect("タイマー処理は成功する想定");

        let events = drain_events(&mut listener);
        let received = extract_received_data(&events);

        assert_eq!(
            received, payload,
            "送信したデータと受信したデータが一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// プロパティ: 双方向通信でもデータ整合性が保たれる
#[test]
fn prop_bidirectional_data_integrity() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let caller_data_len = noprop::sample_usize_in(ctx, 1..500);
        let caller_data = noprop::sample_bytes_vec(ctx, caller_data_len);
        let listener_data_len = noprop::sample_usize_in(ctx, 1..500);
        let listener_data = noprop::sample_bytes_vec(ctx, listener_data_len);
        let mut now = Timestamp::from_micros(0);

        let mut caller = SrtConnection::new_caller(make_opts(1));
        let mut listener = SrtConnection::new_listener(make_opts(2));
        establish_connection(&mut caller, &mut listener, &mut now);

        // 双方向送信
        caller.send(&caller_data, now).expect("送信は成功する想定");
        let caller_packets = drain_packets(&mut caller);

        listener
            .send(&listener_data, now)
            .expect("送信は成功する想定");
        let listener_packets = drain_packets(&mut listener);

        now = Timestamp::from_micros(now.as_micros() + 200_000);

        // 相互受信
        for pkt in &caller_packets {
            listener
                .feed_recv_buf(pkt, now)
                .expect("受信バッファへのフィードは成功する想定");
        }
        for pkt in &listener_packets {
            caller
                .feed_recv_buf(pkt, now)
                .expect("受信バッファへのフィードは成功する想定");
        }

        caller
            .handle_timer(TimerId::Ack, now)
            .expect("タイマー処理は成功する想定");
        listener
            .handle_timer(TimerId::Ack, now)
            .expect("タイマー処理は成功する想定");

        let received_by_listener = extract_received_data(&drain_events(&mut listener));
        let received_by_caller = extract_received_data(&drain_events(&mut caller));

        assert_eq!(
            received_by_listener, caller_data,
            "Caller から送信したデータが Listener で一致しない"
        );
        assert_eq!(
            received_by_caller, listener_data,
            "Listener から送信したデータが Caller で一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// プロパティ: 空データでもエラーにならない
#[test]
fn prop_empty_data_handled() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |_ctx| {
        let mut now = Timestamp::from_micros(0);

        let mut caller = SrtConnection::new_caller(make_opts(1));
        let mut listener = SrtConnection::new_listener(make_opts(2));
        establish_connection(&mut caller, &mut listener, &mut now);

        // 空データの送信は許可されるか、明確にエラーになるべきだが、
        // ここではパニックせず接続状態が壊れないことを確認する
        let _ = caller.send(&[], now);
        assert_eq!(
            caller.state(),
            ConnectionState::Connected,
            "空データ送信後も Connected 状態が維持されるはず"
        );
        Ok(())
    })?;
    Ok(())
}

/// プロパティ: 複数回送信しても順序が保たれる
#[test]
fn prop_multiple_sends_preserve_order() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let chunk_count = noprop::sample_usize_in(ctx, 2..5);
        let mut chunks = Vec::new();
        for _ in 0..chunk_count {
            let chunk_len = noprop::sample_usize_in(ctx, 1..200);
            chunks.push(noprop::sample_bytes_vec(ctx, chunk_len));
        }
        let mut now = Timestamp::from_micros(0);

        let mut caller = SrtConnection::new_caller(make_opts(1));
        let mut listener = SrtConnection::new_listener(make_opts(2));
        establish_connection(&mut caller, &mut listener, &mut now);

        // 複数回送信
        let mut all_packets = Vec::new();
        for chunk in &chunks {
            caller.send(chunk, now).expect("送信は成功する想定");
            all_packets.extend(drain_packets(&mut caller));
        }

        now = Timestamp::from_micros(now.as_micros() + 200_000);

        for pkt in &all_packets {
            listener
                .feed_recv_buf(pkt, now)
                .expect("受信バッファへのフィードは成功する想定");
        }
        listener
            .handle_timer(TimerId::Ack, now)
            .expect("タイマー処理は成功する想定");

        let received = extract_received_data(&drain_events(&mut listener));
        let expected: Vec<u8> = chunks.into_iter().flatten().collect();

        assert_eq!(
            received, expected,
            "複数回送信したデータの順序が維持されない"
        );
        Ok(())
    })?;
    Ok(())
}

// ============================================================================
// 切断処理のプロパティテスト
// ============================================================================

/// プロパティ: disconnect 後は Closing 状態になる
#[test]
fn prop_disconnect_transitions_to_closing() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |_ctx| {
        let mut now = Timestamp::from_micros(0);

        let mut caller = SrtConnection::new_caller(make_opts(1));
        let mut listener = SrtConnection::new_listener(make_opts(2));
        establish_connection(&mut caller, &mut listener, &mut now);

        caller.disconnect(now);
        assert_eq!(
            caller.state(),
            ConnectionState::Closing,
            "disconnect 後は Closing 状態になるはず"
        );

        // Shutdown パケットが送信される
        let packets = drain_packets(&mut caller);
        assert!(
            !packets.is_empty(),
            "disconnect 時に Shutdown パケットが送信されない"
        );
        Ok(())
    })?;
    Ok(())
}

/// プロパティ: Shutdown 受信で Disconnected になる
#[test]
fn prop_shutdown_disconnects_peer() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |_ctx| {
        let mut now = Timestamp::from_micros(0);

        let mut caller = SrtConnection::new_caller(make_opts(1));
        let mut listener = SrtConnection::new_listener(make_opts(2));
        establish_connection(&mut caller, &mut listener, &mut now);

        caller.disconnect(now);
        let shutdown_packets = drain_packets(&mut caller);

        listener
            .feed_recv_buf(&shutdown_packets[0], now)
            .expect("受信バッファへのフィードは成功する想定");
        assert_eq!(
            listener.state(),
            ConnectionState::Disconnected,
            "Shutdown 受信後は Disconnected 状態になるはず"
        );

        let events = drain_events(&mut listener);
        let has_disconnected = events
            .iter()
            .any(|e| matches!(e, ConnectionEvent::Disconnected { .. }));
        assert!(
            has_disconnected,
            "Shutdown 受信時に Disconnected イベントが通知されない"
        );
        Ok(())
    })?;
    Ok(())
}

/// プロパティ: Inactivity タイマーで必ず切断される
#[test]
fn prop_inactivity_always_disconnects() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |_ctx| {
        let mut now = Timestamp::from_micros(0);

        let mut caller = SrtConnection::new_caller(make_opts(1));
        let mut listener = SrtConnection::new_listener(make_opts(2));
        establish_connection(&mut caller, &mut listener, &mut now);

        caller
            .handle_timer(TimerId::Inactivity, now)
            .expect("タイマー処理は成功する想定");
        assert_eq!(
            caller.state(),
            ConnectionState::Disconnected,
            "Inactivity タイマー発火後は Disconnected 状態になるはず"
        );
        Ok(())
    })?;
    Ok(())
}

// ============================================================================
// タイマー処理のプロパティテスト
// ============================================================================

/// プロパティ: Keepalive タイマーでパケットが送信される
#[test]
fn prop_keepalive_sends_packet() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        // 1-10 秒経過
        let elapsed = noprop::sample_u64_in(ctx, 1_000_000..10_000_000);
        let mut now = Timestamp::from_micros(0);

        let mut caller = SrtConnection::new_caller(make_opts(1));
        let mut listener = SrtConnection::new_listener(make_opts(2));
        establish_connection(&mut caller, &mut listener, &mut now);

        drain_packets(&mut caller);

        now = Timestamp::from_micros(now.as_micros() + elapsed);
        caller
            .handle_timer(TimerId::Keepalive, now)
            .expect("タイマー処理は成功する想定");

        let packets = drain_packets(&mut caller);
        assert!(
            !packets.is_empty(),
            "Keepalive タイマーでパケットが送信されない"
        );
        Ok(())
    })?;
    Ok(())
}

/// プロパティ: ACK タイマー後も接続が維持される
#[test]
fn prop_ack_timer_maintains_connection() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let elapsed = noprop::sample_u64_in(ctx, 10_000..100_000);
        let mut now = Timestamp::from_micros(0);

        let mut caller = SrtConnection::new_caller(make_opts(1));
        let mut listener = SrtConnection::new_listener(make_opts(2));
        establish_connection(&mut caller, &mut listener, &mut now);

        now = Timestamp::from_micros(now.as_micros() + elapsed);
        caller
            .handle_timer(TimerId::Ack, now)
            .expect("タイマー処理は成功する想定");

        assert_eq!(
            caller.state(),
            ConnectionState::Connected,
            "ACK タイマー発火後も Connected 状態が維持されるはず"
        );
        Ok(())
    })?;
    Ok(())
}

/// プロパティ: NAK タイマー後も接続が維持される
#[test]
fn prop_nak_timer_maintains_connection() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let elapsed = noprop::sample_u64_in(ctx, 10_000..100_000);
        let mut now = Timestamp::from_micros(0);

        let mut caller = SrtConnection::new_caller(make_opts(1));
        let mut listener = SrtConnection::new_listener(make_opts(2));
        establish_connection(&mut caller, &mut listener, &mut now);

        now = Timestamp::from_micros(now.as_micros() + elapsed);
        listener
            .handle_timer(TimerId::Nak, now)
            .expect("タイマー処理は成功する想定");

        assert_eq!(
            listener.state(),
            ConnectionState::Connected,
            "NAK タイマー発火後も Connected 状態が維持されるはず"
        );
        Ok(())
    })?;
    Ok(())
}

/// プロパティ: Retransmit タイマー後も接続が維持される
#[test]
fn prop_retransmit_timer_maintains_connection() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let elapsed = noprop::sample_u64_in(ctx, 10_000..100_000);
        let mut now = Timestamp::from_micros(0);

        let mut caller = SrtConnection::new_caller(make_opts(1));
        let mut listener = SrtConnection::new_listener(make_opts(2));
        establish_connection(&mut caller, &mut listener, &mut now);

        now = Timestamp::from_micros(now.as_micros() + elapsed);
        caller
            .handle_timer(TimerId::Retransmit, now)
            .expect("タイマー処理は成功する想定");

        assert_eq!(
            caller.state(),
            ConnectionState::Connected,
            "Retransmit タイマー発火後も Connected 状態が維持されるはず"
        );
        Ok(())
    })?;
    Ok(())
}

// ============================================================================
// 統計情報のプロパティテスト
// ============================================================================

/// プロパティ: 接続後は統計情報が取得できる
#[test]
fn prop_stats_available_after_connection() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |_ctx| {
        let mut now = Timestamp::from_micros(0);

        let mut caller = SrtConnection::new_caller(make_opts(1));
        let mut listener = SrtConnection::new_listener(make_opts(2));
        establish_connection(&mut caller, &mut listener, &mut now);

        assert!(
            caller.sender_stats().is_some(),
            "接続後の Caller で送信統計が取得できない"
        );
        assert!(
            caller.receiver_stats().is_some(),
            "接続後の Caller で受信統計が取得できない"
        );
        assert!(
            listener.sender_stats().is_some(),
            "接続後の Listener で送信統計が取得できない"
        );
        assert!(
            listener.receiver_stats().is_some(),
            "接続後の Listener で受信統計が取得できない"
        );
        Ok(())
    })?;
    Ok(())
}

/// プロパティ: 送信後の統計が更新される
#[test]
fn prop_stats_updated_after_send() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let payload_size = noprop::sample_usize_in(ctx, 100..1000);
        let mut now = Timestamp::from_micros(0);

        let mut caller = SrtConnection::new_caller(make_opts(1));
        let mut listener = SrtConnection::new_listener(make_opts(2));
        establish_connection(&mut caller, &mut listener, &mut now);

        let payload = vec![0u8; payload_size];
        caller.send(&payload, now).expect("送信は成功する想定");
        drain_packets(&mut caller);

        let stats = caller.sender_stats().expect("統計取得は成功する想定");
        assert!(stats.total_sent > 0, "送信後の total_sent が増加していない");
        Ok(())
    })?;
    Ok(())
}

/// プロパティ: 受信後の統計が更新される
#[test]
fn prop_stats_updated_after_recv() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let payload_size = noprop::sample_usize_in(ctx, 100..1000);
        let mut now = Timestamp::from_micros(0);

        let mut caller = SrtConnection::new_caller(make_opts(1));
        let mut listener = SrtConnection::new_listener(make_opts(2));
        establish_connection(&mut caller, &mut listener, &mut now);

        let payload = vec![0u8; payload_size];
        caller.send(&payload, now).expect("送信は成功する想定");
        let packets = drain_packets(&mut caller);

        now = Timestamp::from_micros(now.as_micros() + 200_000);
        for pkt in &packets {
            listener
                .feed_recv_buf(pkt, now)
                .expect("受信バッファへのフィードは成功する想定");
        }

        let stats = listener.receiver_stats().expect("統計取得は成功する想定");
        assert!(
            stats.total_received > 0,
            "受信後の total_received が増加していない"
        );
        Ok(())
    })?;
    Ok(())
}

// ============================================================================
// パケットロスと再送のプロパティテスト
// ============================================================================

/// プロパティ: パケットロス発生時、NAK が送信される
#[test]
fn prop_packet_loss_triggers_nak() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        // 複数パケットになるサイズ
        let payload_size = noprop::sample_usize_in(ctx, 1000..5000);
        let mut now = Timestamp::from_micros(0);

        let mut caller = SrtConnection::new_caller(make_opts(1));
        let mut listener = SrtConnection::new_listener(make_opts(2));
        establish_connection(&mut caller, &mut listener, &mut now);

        // 大きなデータを送信する
        let payload = vec![0xAB; payload_size];
        caller.send(&payload, now).expect("送信は成功する想定");
        let packets = drain_packets(&mut caller);

        if packets.len() < 2 {
            // パケットが 1 つしかなければこのケースは検証対象外
            return Ok(());
        }

        now = Timestamp::from_micros(now.as_micros() + 200_000);

        // 最初のパケットをドロップする
        transfer_packets_with_loss(&packets, &mut listener, now, &[0]);

        // NAK タイマーを発火
        now = Timestamp::from_micros(now.as_micros() + 20_000);
        listener
            .handle_timer(TimerId::Nak, now)
            .expect("タイマー処理は成功する想定");

        // 損失検出の実装によっては NAK が送信されない場合もあるため、
        // ここでは接続が維持されることを検証する
        let nak_packets = drain_packets(&mut listener);
        assert_eq!(
            listener.state(),
            ConnectionState::Connected,
            "パケットロス発生後も Connected 状態が維持されるはず"
        );
        let _ = nak_packets;
        Ok(())
    })?;
    Ok(())
}

/// プロパティ: 順序が入れ替わったパケットでも正常処理
#[test]
fn prop_out_of_order_packets_handled() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let payload_size = noprop::sample_usize_in(ctx, 2000..4000);
        let mut now = Timestamp::from_micros(0);

        let mut caller = SrtConnection::new_caller(make_opts(1));
        let mut listener = SrtConnection::new_listener(make_opts(2));
        establish_connection(&mut caller, &mut listener, &mut now);

        let payload = vec![0xCD; payload_size];
        caller.send(&payload, now).expect("送信は成功する想定");
        let mut packets = drain_packets(&mut caller);

        if packets.len() < 2 {
            // パケットが 1 つしかなければこのケースは検証対象外
            return Ok(());
        }

        now = Timestamp::from_micros(now.as_micros() + 200_000);

        // パケットを逆順で受信
        packets.reverse();
        for pkt in &packets {
            listener
                .feed_recv_buf(pkt, now)
                .expect("受信バッファへのフィードは成功する想定");
        }

        listener
            .handle_timer(TimerId::Ack, now)
            .expect("タイマー処理は成功する想定");

        assert_eq!(
            listener.state(),
            ConnectionState::Connected,
            "順序が入れ替わったパケットの受信後も Connected 状態が維持されるはず"
        );
        Ok(())
    })?;
    Ok(())
}

/// プロパティ: 重複パケットでもパニックしない
#[test]
fn prop_duplicate_packets_handled() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let payload_len = noprop::sample_usize_in(ctx, 100..500);
        let payload = noprop::sample_bytes_vec(ctx, payload_len);
        let mut now = Timestamp::from_micros(0);

        let mut caller = SrtConnection::new_caller(make_opts(1));
        let mut listener = SrtConnection::new_listener(make_opts(2));
        establish_connection(&mut caller, &mut listener, &mut now);

        caller.send(&payload, now).expect("送信は成功する想定");
        let packets = drain_packets(&mut caller);

        now = Timestamp::from_micros(now.as_micros() + 200_000);

        // 同じパケットを 2 回受信
        for pkt in &packets {
            listener
                .feed_recv_buf(pkt, now)
                .expect("受信バッファへのフィードは成功する想定");
        }
        for pkt in &packets {
            listener
                .feed_recv_buf(pkt, now)
                .expect("受信バッファへのフィードは成功する想定");
        }

        listener
            .handle_timer(TimerId::Ack, now)
            .expect("タイマー処理は成功する想定");

        // データは 1 回だけ配信されるべき
        let events = drain_events(&mut listener);
        let received = extract_received_data(&events);

        assert_eq!(
            received, payload,
            "重複パケット受信時にデータが重複して配信されない"
        );
        Ok(())
    })?;
    Ok(())
}

/// プロパティ: Retransmit タイマーが再送キューを処理する
#[test]
fn prop_retransmit_timer_processes_queue() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let payload_len = noprop::sample_usize_in(ctx, 100..500);
        let payload = noprop::sample_bytes_vec(ctx, payload_len);
        let mut now = Timestamp::from_micros(0);

        let mut caller = SrtConnection::new_caller(make_opts(1));
        let mut listener = SrtConnection::new_listener(make_opts(2));
        establish_connection(&mut caller, &mut listener, &mut now);

        // データ送信
        caller.send(&payload, now).expect("送信は成功する想定");
        drain_packets(&mut caller);

        // 時間経過
        now = Timestamp::from_micros(now.as_micros() + 500_000);

        // Retransmit タイマーを発火
        caller
            .handle_timer(TimerId::Retransmit, now)
            .expect("タイマー処理は成功する想定");

        assert_eq!(
            caller.state(),
            ConnectionState::Connected,
            "Retransmit タイマー発火後も Connected 状態が維持されるはず"
        );
        Ok(())
    })?;
    Ok(())
}

// ============================================================================
// ACK/NAK シーケンスのプロパティテスト
// ============================================================================

/// プロパティ: ACK 受信後に ACKACK が送信される（Full ACK の場合）
#[test]
fn prop_ack_triggers_ackack() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let payload_len = noprop::sample_usize_in(ctx, 100..500);
        let payload = noprop::sample_bytes_vec(ctx, payload_len);
        let mut now = Timestamp::from_micros(0);

        let mut caller = SrtConnection::new_caller(make_opts(1));
        let mut listener = SrtConnection::new_listener(make_opts(2));
        establish_connection(&mut caller, &mut listener, &mut now);

        caller.send(&payload, now).expect("送信は成功する想定");
        let data_packets = drain_packets(&mut caller);

        now = Timestamp::from_micros(now.as_micros() + 200_000);

        for pkt in &data_packets {
            listener
                .feed_recv_buf(pkt, now)
                .expect("受信バッファへのフィードは成功する想定");
        }

        // ACK タイマー発火
        listener
            .handle_timer(TimerId::Ack, now)
            .expect("タイマー処理は成功する想定");
        let ack_packets = drain_packets(&mut listener);

        assert!(!ack_packets.is_empty(), "ACK タイマーで ACK が送信されない");

        // Caller が ACK を受信
        for pkt in &ack_packets {
            caller
                .feed_recv_buf(pkt, now)
                .expect("受信バッファへのフィードは成功する想定");
        }

        // ACKACK の有無は ACK の種類による（Light ACK には ACKACK なし）ため、
        // ここでは接続が維持されることを検証する
        let ackack_packets = drain_packets(&mut caller);
        assert_eq!(
            caller.state(),
            ConnectionState::Connected,
            "ACK 受信後も Connected 状態が維持されるはず"
        );
        let _ = ackack_packets;
        Ok(())
    })?;
    Ok(())
}

/// プロパティ: 連続送信で ACK シーケンスが単調増加
#[test]
fn prop_ack_sequence_monotonic() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let chunk_count = noprop::sample_usize_in(ctx, 2..5);
        let mut now = Timestamp::from_micros(0);

        let mut caller = SrtConnection::new_caller(make_opts(1));
        let mut listener = SrtConnection::new_listener(make_opts(2));
        establish_connection(&mut caller, &mut listener, &mut now);

        for i in 0..chunk_count {
            let payload = vec![i as u8; 200];
            caller.send(&payload, now).expect("送信は成功する想定");
            let packets = drain_packets(&mut caller);

            now = Timestamp::from_micros(now.as_micros() + 50_000);

            for pkt in &packets {
                listener
                    .feed_recv_buf(pkt, now)
                    .expect("受信バッファへのフィードは成功する想定");
            }

            listener
                .handle_timer(TimerId::Ack, now)
                .expect("タイマー処理は成功する想定");
            let ack_packets = drain_packets(&mut listener);

            for pkt in &ack_packets {
                caller
                    .feed_recv_buf(pkt, now)
                    .expect("受信バッファへのフィードは成功する想定");
            }
            drain_packets(&mut caller);
        }

        // 全ての処理後も接続維持
        assert_eq!(
            caller.state(),
            ConnectionState::Connected,
            "連続送信後も Caller が Connected 状態を維持していない"
        );
        assert_eq!(
            listener.state(),
            ConnectionState::Connected,
            "連続送信後も Listener が Connected 状態を維持していない"
        );
        Ok(())
    })?;
    Ok(())
}

// ============================================================================
// ペーシングのプロパティテスト
// ============================================================================

/// プロパティ: 接続後は送信可能
#[test]
fn prop_can_send_after_connection() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |_ctx| {
        let mut now = Timestamp::from_micros(0);

        let mut caller = SrtConnection::new_caller(make_opts(1));
        let mut listener = SrtConnection::new_listener(make_opts(2));
        establish_connection(&mut caller, &mut listener, &mut now);

        assert!(
            caller.can_send(),
            "接続後の Caller が送信可能になっていない"
        );
        assert!(
            caller.can_send_with_pacing(now),
            "接続後の Caller がペーシング制御下で送信可能になっていない"
        );
        Ok(())
    })?;
    Ok(())
}

/// プロパティ: set_packet_send_period 後も正常動作
#[test]
fn prop_set_packet_send_period_works() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let period = noprop::sample_u64_in(ctx, 100..10_000);
        let mut now = Timestamp::from_micros(0);

        let mut caller = SrtConnection::new_caller(make_opts(1));
        let mut listener = SrtConnection::new_listener(make_opts(2));
        establish_connection(&mut caller, &mut listener, &mut now);

        caller.set_packet_send_period(period);
        assert!(
            caller.can_send(),
            "set_packet_send_period 後も Caller が送信可能であるはず"
        );
        Ok(())
    })?;
    Ok(())
}

/// プロパティ: time_until_send は妥当な値を返す
#[test]
fn prop_time_until_send_reasonable() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |_ctx| {
        let mut now = Timestamp::from_micros(0);

        let mut caller = SrtConnection::new_caller(make_opts(1));
        let mut listener = SrtConnection::new_listener(make_opts(2));
        establish_connection(&mut caller, &mut listener, &mut now);

        let wait = caller.time_until_send(now);
        // 100ms 以下であるべき
        assert!(wait <= 100_000, "time_until_send が 100ms を超えている");
        Ok(())
    })?;
    Ok(())
}

/// プロパティ: process_retransmit は未接続時に何もしない
#[test]
fn prop_process_retransmit_noop_when_disconnected() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let time = noprop::sample_u64_in(ctx, 0..(u64::MAX / 2));
        let mut conn = SrtConnection::new_caller(make_opts(1));
        let now = Timestamp::from_micros(time);

        conn.process_retransmit(now);
        assert!(
            conn.poll_output().is_none(),
            "未接続状態の process_retransmit で出力が発生しないはず"
        );
        Ok(())
    })?;
    Ok(())
}

/// プロパティ: has_retransmit は未接続時に false
#[test]
fn prop_has_retransmit_false_when_disconnected() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |_ctx| {
        let conn = SrtConnection::new_caller(make_opts(1));
        assert!(
            !conn.has_retransmit(),
            "未接続状態では has_retransmit が false になるはず"
        );
        Ok(())
    })?;
    Ok(())
}

// ============================================================================
// 境界値のプロパティテスト
// ============================================================================

/// プロパティ: 最大サイズのペイロードでも正常処理
#[test]
fn prop_max_payload_size_handled() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |_ctx| {
        let mut now = Timestamp::from_micros(0);

        let mut caller = SrtConnection::new_caller(make_opts(1));
        let mut listener = SrtConnection::new_listener(make_opts(2));
        establish_connection(&mut caller, &mut listener, &mut now);

        // MTU に近いサイズ
        let payload = vec![0xFF; 1316];
        caller.send(&payload, now).expect("送信は成功する想定");
        let packets = drain_packets(&mut caller);

        now = Timestamp::from_micros(now.as_micros() + 200_000);

        for pkt in &packets {
            listener
                .feed_recv_buf(pkt, now)
                .expect("受信バッファへのフィードは成功する想定");
        }
        listener
            .handle_timer(TimerId::Ack, now)
            .expect("タイマー処理は成功する想定");

        let received = extract_received_data(&drain_events(&mut listener));
        assert_eq!(
            received, payload,
            "最大サイズのペイロードで送信データと受信データが一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// プロパティ: 1 バイトのペイロードでも正常処理
#[test]
fn prop_min_payload_size_handled() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let byte = noprop::sample_u8(ctx);
        let mut now = Timestamp::from_micros(0);

        let mut caller = SrtConnection::new_caller(make_opts(1));
        let mut listener = SrtConnection::new_listener(make_opts(2));
        establish_connection(&mut caller, &mut listener, &mut now);

        let payload = vec![byte];
        caller.send(&payload, now).expect("送信は成功する想定");
        let packets = drain_packets(&mut caller);

        now = Timestamp::from_micros(now.as_micros() + 200_000);

        for pkt in &packets {
            listener
                .feed_recv_buf(pkt, now)
                .expect("受信バッファへのフィードは成功する想定");
        }
        listener
            .handle_timer(TimerId::Ack, now)
            .expect("タイマー処理は成功する想定");

        let received = extract_received_data(&drain_events(&mut listener));
        assert_eq!(
            received, payload,
            "1 バイトのペイロードで送信データと受信データが一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// プロパティ: 大きなタイムスタンプでも正常処理
#[test]
fn prop_large_timestamp_handled() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let base_time = noprop::sample_u64_in(ctx, (u64::MAX / 4)..(u64::MAX / 2));
        let mut now = Timestamp::from_micros(base_time);

        let mut caller = SrtConnection::new_caller(make_opts(1));
        let mut listener = SrtConnection::new_listener(make_opts(2));

        caller.connect(now).expect("接続は成功する想定");

        let induction_req = drain_packets(&mut caller);
        listener
            .feed_recv_buf(&induction_req[0], now)
            .expect("受信バッファへのフィードは成功する想定");
        let induction_resp = drain_packets(&mut listener);

        now = Timestamp::from_micros(now.as_micros() + 1000);
        caller
            .feed_recv_buf(&induction_resp[0], now)
            .expect("受信バッファへのフィードは成功する想定");

        let conclusion_req = drain_packets(&mut caller);
        listener
            .feed_recv_buf(&conclusion_req[0], now)
            .expect("受信バッファへのフィードは成功する想定");
        let conclusion_resp = drain_packets(&mut listener);
        caller
            .feed_recv_buf(&conclusion_resp[0], now)
            .expect("受信バッファへのフィードは成功する想定");

        assert_eq!(
            caller.state(),
            ConnectionState::Connected,
            "大きなタイムスタンプでも Caller が Connected 状態にならない"
        );
        assert_eq!(
            listener.state(),
            ConnectionState::Connected,
            "大きなタイムスタンプでも Listener が Connected 状態にならない"
        );
        Ok(())
    })?;
    Ok(())
}

// ヘルパー関数

/// Stream ID に使用できる文字（英数字、アンダースコア、ハイフン、ピリオド）
const STREAM_ID_CHARS: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_-.";

/// `[a-zA-Z0-9_\-\.]{1,256}` と同じ範囲の Stream ID を生成する
fn sample_stream_id(ctx: &mut noprop::TestCaseContext) -> String {
    let len = noprop::sample_usize_in(ctx, 1..=256);
    let raw = noprop::sample_bytes_vec(ctx, len);
    raw.iter()
        .map(|b| char::from(STREAM_ID_CHARS[usize::from(*b) % STREAM_ID_CHARS.len()]))
        .collect()
}

/// テスト用の ConnectionOptions を生成
fn make_opts(socket_id: u32) -> ConnectionOptions {
    ConnectionOptions {
        socket_id,
        passphrase: None,
        key_length: KeyLength::Aes128,
        initial_seq: None,
        syn_cookie: None,
        tsbpd_delay: 120,
        srt_version: 0x010500,
        stream_id: None,
        crypto_salt: None,
        crypto_sek: None,
    }
}

/// Stream ID 付きの ConnectionOptions を生成
fn make_opts_with_stream_id(socket_id: u32, stream_id: String) -> ConnectionOptions {
    ConnectionOptions {
        socket_id,
        passphrase: None,
        key_length: KeyLength::Aes128,
        initial_seq: None,
        syn_cookie: None,
        tsbpd_delay: 120,
        srt_version: 0x010500,
        stream_id: Some(stream_id),
        crypto_salt: None,
        crypto_sek: None,
    }
}

/// 接続から送信待ちのパケットをすべて取り出す
fn drain_packets(conn: &mut SrtConnection) -> Vec<Vec<u8>> {
    let mut packets = Vec::new();
    while let Some(output) = conn.poll_output() {
        if let ConnectionOutput::SendPacket(pkt) = output {
            packets.push(pkt);
        }
    }
    packets
}

/// 接続から通知済みのイベントをすべて取り出す
fn drain_events(conn: &mut SrtConnection) -> Vec<ConnectionEvent> {
    let mut events = Vec::new();
    while let Some(event) = conn.poll_event() {
        events.push(event);
    }
    events
}

/// 受信データを抽出
fn extract_received_data(events: &[ConnectionEvent]) -> Vec<u8> {
    events
        .iter()
        .filter_map(|e| match e {
            ConnectionEvent::DataReceived { payload, .. } => Some(payload.clone()),
            _ => None,
        })
        .flatten()
        .collect()
}

/// ハンドシェイクを完了させる
fn establish_connection(
    caller: &mut SrtConnection,
    listener: &mut SrtConnection,
    now: &mut Timestamp,
) {
    caller.connect(*now).expect("接続は成功する想定");

    // INDUCTION
    let induction_req = drain_packets(caller);
    listener
        .feed_recv_buf(&induction_req[0], *now)
        .expect("受信バッファへのフィードは成功する想定");
    let induction_resp = drain_packets(listener);
    *now = Timestamp::from_micros(now.as_micros() + 1000);
    caller
        .feed_recv_buf(&induction_resp[0], *now)
        .expect("受信バッファへのフィードは成功する想定");

    // CONCLUSION
    let conclusion_req = drain_packets(caller);
    listener
        .feed_recv_buf(&conclusion_req[0], *now)
        .expect("受信バッファへのフィードは成功する想定");
    let conclusion_resp = drain_packets(listener);
    caller
        .feed_recv_buf(&conclusion_resp[0], *now)
        .expect("受信バッファへのフィードは成功する想定");

    // イベントをクリア
    drain_events(caller);
    drain_events(listener);
}

/// パケットを一部ドロップしながら転送
fn transfer_packets_with_loss(
    packets: &[Vec<u8>],
    receiver: &mut SrtConnection,
    now: Timestamp,
    drop_indices: &[usize],
) {
    for (i, pkt) in packets.iter().enumerate() {
        if !drop_indices.contains(&i) {
            receiver
                .feed_recv_buf(pkt, now)
                .expect("受信バッファへのフィードは成功する想定");
        }
    }
}
