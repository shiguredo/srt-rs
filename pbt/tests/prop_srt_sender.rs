//! SRT 送信バッファのプロパティベーステスト

use noprop::TestResult;
use shiguredo_srt::srt_sender::SenderBuffer;
use shiguredo_srt::time::Timestamp;

/// SenderBuffer::new が初期状態を正しく設定することを確認する
#[test]
fn prop_sender_buffer_new() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let initial_seq = noprop::sample_u32_in(ctx, 0..0x7FFF_FFFF);
        let flow_window = noprop::sample_u32_in(ctx, 1..10000);
        let latency_ms = noprop::sample_u16_in(ctx, 0..1000);

        let buf = SenderBuffer::new(initial_seq, flow_window, latency_ms);

        assert_eq!(
            buf.next_sequence_number(),
            initial_seq,
            "生成直後の次シーケンス番号が初期シーケンス番号と一致しない"
        );
        assert!(buf.can_send(), "パケット未送信なのに送信不可と判定された");
        assert!(buf.is_empty(), "生成直後のバッファが空でない");
        assert_eq!(
            buf.packets_in_flight(),
            0,
            "生成直後の送信中パケット数が 0 でない"
        );
        Ok(())
    })?;
    Ok(())
}

/// push がシーケンス番号を払い出して 1 つ進めることを確認する
#[test]
fn prop_sender_buffer_push_increments_seq() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let initial_seq = noprop::sample_u32_in(ctx, 0..0x7FFF_FF00);
        let payload_len = noprop::sample_usize_in(ctx, 1..1000);

        let mut buf = SenderBuffer::new(initial_seq, 8192, 120);
        let now = Timestamp::from_micros(0);
        let payload = vec![0u8; payload_len];

        let packet = buf.push(payload, 100, 12345, now);
        let pkt = packet.expect("送信パケットは Some になる想定");

        assert_eq!(
            pkt.sequence_number, initial_seq,
            "送信パケットのシーケンス番号が初期シーケンス番号と一致しない"
        );
        assert_eq!(
            pkt.payload.len(),
            payload_len,
            "送信パケットのペイロード長が指定した長さと一致しない"
        );
        assert_eq!(
            buf.next_sequence_number(),
            (initial_seq + 1) & 0x7FFF_FFFF,
            "送信後の次シーケンス番号が 1 つ進んでいない"
        );
        assert_eq!(
            buf.packets_in_flight(),
            1,
            "送信後の送信中パケット数が 1 でない"
        );
        Ok(())
    })?;
    Ok(())
}

/// 複数回の push でシーケンス番号と送信中パケット数が連続して増えることを確認する
#[test]
fn prop_sender_buffer_push_multiple() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        // 初期 congestion_window は 16 である
        let initial_seq = noprop::sample_u32_in(ctx, 0..0x7FFF_FF00);
        let count = noprop::sample_usize_in(ctx, 1..16);

        let mut buf = SenderBuffer::new(initial_seq, 8192, 120);
        let now = Timestamp::from_micros(0);

        for i in 0..count {
            assert!(
                buf.push(vec![i as u8], 100, 12345, now).is_some(),
                "送信ウィンドウ内のパケット送信が失敗した"
            );
        }

        assert_eq!(
            buf.packets_in_flight(),
            count as u32,
            "送信中パケット数が送信回数と一致しない"
        );
        assert_eq!(
            buf.next_sequence_number(),
            (initial_seq.wrapping_add(count as u32)) & 0x7FFF_FFFF,
            "送信後の次シーケンス番号が送信回数だけ進んでいない"
        );
        Ok(())
    })?;
    Ok(())
}

/// ACK 処理で ACK 済みのパケットだけがバッファから解放されることを確認する
#[test]
fn prop_sender_buffer_ack_clears_packets() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        // 初期 congestion_window は 16 である
        let initial_seq = noprop::sample_u32_in(ctx, 0..0x7FFF_FF00);
        let count = noprop::sample_usize_in(ctx, 1..16);
        let ack_count = noprop::sample_usize_in(ctx, 0..16);

        let mut buf = SenderBuffer::new(initial_seq, 8192, 120);
        let now = Timestamp::from_micros(0);

        // パケットを送信する
        for i in 0..count {
            assert!(
                buf.push(vec![i as u8], 100, 12345, now).is_some(),
                "送信ウィンドウ内のパケット送信が失敗した"
            );
        }

        // ACK を処理する
        let ack_seq = initial_seq.wrapping_add(ack_count.min(count) as u32) & 0x7FFF_FFFF;
        buf.handle_ack(ack_seq);

        let expected_remaining = count.saturating_sub(ack_count);
        assert_eq!(
            buf.packets_in_flight(),
            expected_remaining as u32,
            "ACK 処理後の送信中パケット数が ACK されていないパケット数と一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// NAK で指定した送信済みパケットが再送待ちになることを確認する
#[test]
fn prop_sender_buffer_nak_adds_to_loss_list() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let initial_seq = noprop::sample_u32_in(ctx, 0..0x7FFF_FF00);

        let mut buf = SenderBuffer::new(initial_seq, 8192, 120);
        let now = Timestamp::from_micros(0);

        // 3 パケット送信する
        for payload in [vec![1], vec![2], vec![3]] {
            assert!(
                buf.push(payload, 100, 1, now).is_some(),
                "送信ウィンドウ内のパケット送信が失敗した"
            );
        }

        assert!(!buf.has_retransmit(), "NAK 前なのに再送待ちがある");

        // 中間のパケットを NAK する
        let lost_seq = (initial_seq + 1) & 0x7FFF_FFFF;
        buf.handle_nak(&[lost_seq]);

        assert!(buf.has_retransmit(), "NAK 後なのに再送待ちがない");
        Ok(())
    })?;
    Ok(())
}

/// NAK されたパケットが再送用に取り出され、再送待ちが解消されることを確認する
#[test]
fn prop_sender_buffer_retransmit() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let initial_seq = noprop::sample_u32_in(ctx, 0..0x7FFF_FF00);

        let mut buf = SenderBuffer::new(initial_seq, 8192, 120);
        let now = Timestamp::from_micros(0);

        // 3 パケット送信する
        for payload in [vec![1], vec![2], vec![3]] {
            assert!(
                buf.push(payload, 100, 1, now).is_some(),
                "送信ウィンドウ内のパケット送信が失敗した"
            );
        }

        // 中間のパケットを NAK する
        let lost_seq = (initial_seq + 1) & 0x7FFF_FFFF;
        buf.handle_nak(&[lost_seq]);

        // 再送パケットを取得する
        let retransmit = buf.pop_retransmit(now);
        let pkt = retransmit.expect("再送パケットは Some になる想定");
        assert_eq!(
            pkt.sequence_number, lost_seq,
            "再送パケットのシーケンス番号が NAK で指定した番号と一致しない"
        );
        assert!(pkt.retransmitted, "再送パケットの再送フラグが立っていない");

        // 再送後は loss_list が空になる
        assert!(
            !buf.has_retransmit(),
            "再送パケット取得後も再送待ちが残っている"
        );
        Ok(())
    })?;
    Ok(())
}

/// フローウィンドウ分のパケットを送信すると、それ以上送信できなくなることを確認する
#[test]
fn prop_sender_buffer_flow_window() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        // 初期 congestion_window は 16 である
        let flow_window = noprop::sample_u32_in(ctx, 1..16);

        let mut buf = SenderBuffer::new(0, flow_window, 120);
        buf.set_congestion_window(1000); // フローウィンドウのテスト用に輻輳ウィンドウを増やす
        let now = Timestamp::from_micros(0);

        // フローウィンドウ分のパケットを送信する
        for i in 0..flow_window {
            assert!(
                buf.push(vec![i as u8], 100, 1, now).is_some(),
                "フローウィンドウ内のパケット送信が失敗した"
            );
        }

        // これ以上は送信不可である
        assert!(
            !buf.can_send(),
            "フローウィンドウが満杯なのに送信可能と判定された"
        );
        let packet = buf.push(vec![0], 100, 1, now);
        assert!(
            packet.is_none(),
            "フローウィンドウが満杯なのにパケット送信が成功した"
        );
        Ok(())
    })?;
    Ok(())
}

/// 輻輳ウィンドウ分のパケットを送信すると、それ以上送信できなくなることを確認する
#[test]
fn prop_sender_buffer_congestion_window() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let cwnd = noprop::sample_u32_in(ctx, 1..50);

        let mut buf = SenderBuffer::new(0, 8192, 120);
        buf.set_congestion_window(cwnd);
        let now = Timestamp::from_micros(0);

        // 輻輳ウィンドウ分のパケットを送信する
        for i in 0..cwnd {
            assert!(
                buf.push(vec![i as u8], 100, 1, now).is_some(),
                "輻輳ウィンドウ内のパケット送信が失敗した"
            );
        }

        // これ以上は送信不可である
        assert!(
            !buf.can_send(),
            "輻輳ウィンドウが満杯なのに送信可能と判定された"
        );
        Ok(())
    })?;
    Ok(())
}

/// パケットペーシングが送信間隔に応じて送信可否と待機時間を切り替えることを確認する
#[test]
fn prop_sender_buffer_pacing() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let period = noprop::sample_u64_in(ctx, 100..10000);

        let mut buf = SenderBuffer::new(0, 8192, 120);
        buf.set_packet_send_period(period);

        // 送信時刻を記録する
        let send_time = Timestamp::from_micros(0);
        buf.record_send_time(send_time);

        // 直後は送信不可である
        let half_period = Timestamp::from_micros(period / 2);
        assert!(
            !buf.can_send_with_pacing(half_period),
            "送信間隔の半分で送信可能と判定された"
        );
        assert!(
            buf.time_until_send(half_period) > 0,
            "送信間隔の半分で待機時間が 0 である"
        );

        // period 経過後は送信可能である
        let after_period = Timestamp::from_micros(period);
        assert!(
            buf.can_send_with_pacing(after_period),
            "送信間隔の経過後に送信不可と判定された"
        );
        assert_eq!(
            buf.time_until_send(after_period),
            0,
            "送信間隔の経過後に待機時間が 0 でない"
        );
        Ok(())
    })?;
    Ok(())
}

/// 送信統計が送信回数と送信バイト数に一致することを確認する
#[test]
fn prop_sender_buffer_stats() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        // 初期 congestion_window は 16 である
        let count = noprop::sample_usize_in(ctx, 1..16);

        let mut buf = SenderBuffer::new(0, 8192, 120);
        let now = Timestamp::from_micros(0);

        for i in 0..count {
            assert!(
                buf.push(vec![i as u8; 100], 100, 1, now).is_some(),
                "送信ウィンドウ内のパケット送信が失敗した"
            );
        }

        let stats = buf.stats();
        assert_eq!(
            stats.packets_in_buffer, count as u32,
            "バッファ内パケット数が送信回数と一致しない"
        );
        assert_eq!(
            stats.total_sent, count as u64,
            "送信パケット総数が送信回数と一致しない"
        );
        assert_eq!(
            stats.total_bytes_sent,
            (count * 100) as u64,
            "送信バイト総数が送信ペイロードの合計と一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// 送信から TLPKTDROP 閾値を超えたパケットだけが破棄されることを確認する
#[test]
fn prop_sender_buffer_drop_expired() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let latency_ms = noprop::sample_u16_in(ctx, 10..1000);

        let mut buf = SenderBuffer::new(0, 8192, latency_ms);
        let send_time = Timestamp::from_micros(0);

        // パケットを送信する
        assert!(
            buf.push(vec![1], 100, 1, send_time).is_some(),
            "送信ウィンドウ内のパケット送信が失敗した"
        );
        assert!(
            buf.push(vec![2], 100, 1, send_time).is_some(),
            "送信ウィンドウ内のパケット送信が失敗した"
        );

        // 新閾値: max(latency_us * 125 / 100, 1_000_000)
        let latency_us = latency_ms as u64 * 1000;
        let threshold = (latency_us * 125 / 100).max(1_000_000);

        // 閾値経過前は drop されない
        let before_expire = Timestamp::from_micros(threshold.saturating_sub(1000));
        let dropped = buf.drop_expired(before_expire);
        assert!(
            dropped.is_empty(),
            "TLPKTDROP 閾値の経過前にパケットが破棄された"
        );

        // 閾値経過後は drop される
        let after_expire = Timestamp::from_micros(threshold + 1000);
        let dropped = buf.drop_expired(after_expire);
        assert_eq!(
            dropped.len(),
            2,
            "TLPKTDROP 閾値の経過後に全パケットが破棄されていない"
        );
        Ok(())
    })?;
    Ok(())
}

/// push_message がペイロードを最大ペイロード長ごとに分割することを確認する
#[test]
fn prop_sender_buffer_message_split() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        // congestion_window に収まるようにする
        let payload_size = noprop::sample_usize_in(ctx, 1..1500);
        let max_payload = noprop::sample_usize_in(ctx, 100..500);

        let mut buf = SenderBuffer::new(0, 8192, 120);
        buf.set_congestion_window(1000); // 大きなメッセージ用に輻輳ウィンドウを増やす
        let now = Timestamp::from_micros(0);
        let payload = vec![0u8; payload_size];

        let packets = buf.push_message(&payload, max_payload, 100, 1, now);

        let expected_count = payload_size.div_ceil(max_payload);
        assert_eq!(
            packets.len(),
            expected_count,
            "分割後のパケット数が最大ペイロード長から求めた数と一致しない"
        );

        // 全ペイロードが含まれているか確認する
        let total_bytes: usize = packets.iter().map(|p| p.payload.len()).sum();
        assert_eq!(
            total_bytes, payload_size,
            "分割後のパケットに含まれるペイロードの合計が元のペイロード長と一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// oldest_packet_time がバッファ内で最も古いパケットの送信時刻を返すことを確認する
#[test]
fn prop_sender_buffer_oldest_packet_time() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let initial_seq = noprop::sample_u32_in(ctx, 0..0x7FFF_FF00);

        let mut buf = SenderBuffer::new(initial_seq, 8192, 120);

        // 空の場合は None である
        assert!(
            buf.oldest_packet_time().is_none(),
            "バッファが空なのに最古パケット時刻が返された"
        );

        // パケットを追加する
        let t1 = Timestamp::from_micros(1000);
        assert!(
            buf.push(vec![1], 100, 1, t1).is_some(),
            "送信ウィンドウ内のパケット送信が失敗した"
        );

        let t2 = Timestamp::from_micros(2000);
        assert!(
            buf.push(vec![2], 100, 1, t2).is_some(),
            "送信ウィンドウ内のパケット送信が失敗した"
        );

        // 最古のパケット時刻を取得する
        let oldest = buf.oldest_packet_time();
        let oldest = oldest.expect("最古パケット時刻は Some になる想定");
        assert_eq!(
            oldest.as_micros(),
            1000,
            "最古パケット時刻が最初に送信したパケットの時刻と一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// シーケンス番号が 31-bit のラップアラウンドを跨いで進むことを確認する
#[test]
fn prop_sequence_wraparound() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let offset = noprop::sample_u32_in(ctx, 0..5);

        // シーケンス番号のラップアラウンドをテストする
        let initial_seq = 0x7FFF_FFFF - offset;
        let mut buf = SenderBuffer::new(initial_seq, 8192, 120);
        buf.set_congestion_window(100); // ラップアラウンドのテスト用に輻輳ウィンドウを増やす
        let now = Timestamp::from_micros(0);

        // ラップアラウンドを超えてパケットを送信する
        for _ in 0..(offset + 10) {
            assert!(
                buf.push(vec![0], 100, 1, now).is_some(),
                "送信ウィンドウ内のパケット送信が失敗した"
            );
        }

        // シーケンス番号が正しくラップアラウンドする
        let expected = ((initial_seq as u64 + offset as u64 + 10) & 0x7FFF_FFFF) as u32;
        assert_eq!(
            buf.next_sequence_number(),
            expected,
            "ラップアラウンド後の次シーケンス番号が期待値と一致しない"
        );
        Ok(())
    })?;
    Ok(())
}
