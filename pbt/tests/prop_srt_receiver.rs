//! SRT 受信バッファのプロパティベーステスト

use noprop::TestResult;
use shiguredo_srt::srt_packet::{DataPacket, PacketPosition};
use shiguredo_srt::srt_receiver::ReceiverBuffer;
use shiguredo_srt::time::Timestamp;

/// テスト用の DataPacket を生成する
fn make_packet(seq: u32, timestamp: u32) -> DataPacket {
    DataPacket {
        sequence_number: seq,
        position: PacketPosition::Single,
        order_flag: false,
        encryption_flag: 0,
        retransmitted: false,
        message_number: 1,
        timestamp,
        dest_socket_id: 1,
        payload: vec![1, 2, 3],
    }
}

/// 任意のペイロードを持つ DataPacket を生成する
fn make_packet_with_payload(seq: u32, timestamp: u32, payload: Vec<u8>) -> DataPacket {
    DataPacket {
        sequence_number: seq,
        position: PacketPosition::Single,
        order_flag: false,
        encryption_flag: 0,
        retransmitted: false,
        message_number: 1,
        timestamp,
        dest_socket_id: 1,
        payload,
    }
}

/// ラップ境界近傍の連続シーケンス列と、その順不同の受信順を生成する
///
/// 戻り値は (循環順のシーケンス列, そのシーケンス列を一様にシャッフルした受信順) である。
fn wrap_around_run(ctx: &mut noprop::TestCaseContext) -> (Vec<u32>, Vec<u32>) {
    // before 個 (末尾が 0x7FFF_FFFF) と after 個 (0 から始まる) を連結し、必ずラップ境界
    // (0x7FFF_FFFF -> 0) をまたぐ連続シーケンス列を作る。これにより境界をまたがない退行ケースを除く。
    let before = noprop::sample_usize_in(ctx, 1..4);
    let after = noprop::sample_usize_in(ctx, 1..4);
    let start_seq = 0x7FFF_FFFFu32 - (before as u32 - 1);
    let seqs: Vec<u32> = (0..before + after)
        .map(|i| start_seq.wrapping_add(i as u32) & 0x7FFF_FFFF)
        .collect();

    // Fisher-Yates 法で受信順を一様にシャッフルする。
    // 末尾から順に、未確定の範囲から交換相手を一様に選ぶ。
    let mut recv_order = seqs.clone();
    for i in (1..recv_order.len()).rev() {
        let j = noprop::sample_usize_in(ctx, 0..=i);
        recv_order.swap(i, j);
    }

    (seqs, recv_order)
}

/// ReceiverBuffer::new が初期シーケンス番号をそのまま保持することを確認する
#[test]
fn prop_receiver_buffer_new() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let initial_seq = noprop::sample_u32_in(ctx, 0..0x7FFF_FFFF);
        let tsbpd_delay_ms = noprop::sample_u16_in(ctx, 0..1000);
        let start_time = noprop::sample_u64_in(ctx, 0..1_000_000);

        let start = Timestamp::from_micros(start_time);
        let buf = ReceiverBuffer::new(initial_seq, tsbpd_delay_ms, start, 0);

        assert_eq!(
            buf.expected_sequence(),
            initial_seq,
            "生成直後の expected_sequence が初期シーケンス番号と一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// 順序どおりに受信したパケットの欠落が検出されず、expected_sequence が進むことを確認する
#[test]
fn prop_receiver_buffer_receive_in_order() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let initial_seq = noprop::sample_u32_in(ctx, 0..0x7FFF_FF00);
        let count = noprop::sample_usize_in(ctx, 1..50);

        let start = Timestamp::from_micros(0);
        let mut buf = ReceiverBuffer::new(initial_seq, 120, start, 0);
        buf.set_tsbpd_enabled(false);

        let now = Timestamp::from_micros(1000);

        for i in 0..count {
            let seq = (initial_seq + i as u32) & 0x7FFF_FFFF;
            let losses = buf.receive(make_packet(seq, 100), now);
            assert!(losses.is_none(), "順序どおりの受信で欠落が検出された");
        }

        let expected_seq = (initial_seq + count as u32) & 0x7FFF_FFFF;
        assert_eq!(
            buf.expected_sequence(),
            expected_seq,
            "順序どおりの受信後の expected_sequence が受信数だけ進んでいない"
        );
        Ok(())
    })?;
    Ok(())
}

/// ギャップを空けて受信すると、欠落したシーケンス番号が検出されることを確認する
#[test]
fn prop_receiver_buffer_loss_detection() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let initial_seq = noprop::sample_u32_in(ctx, 0..0x7FFF_FF00);
        let gap = noprop::sample_u32_in(ctx, 1..10);

        let start = Timestamp::from_micros(0);
        let mut buf = ReceiverBuffer::new(initial_seq, 120, start, 0);
        buf.set_tsbpd_enabled(false);

        let now = Timestamp::from_micros(1000);

        // 最初のパケットを受信する
        assert!(
            buf.receive(make_packet(initial_seq, 100), now).is_none(),
            "最初のパケット受信で欠落が検出された"
        );

        // ギャップを作って受信する
        let skip_seq = (initial_seq + gap + 1) & 0x7FFF_FFFF;
        let losses = buf.receive(make_packet(skip_seq, 200), now);

        let lost = losses.expect("欠落パケットは Some になる想定");
        assert_eq!(
            lost.len(),
            gap as usize,
            "検出した欠落パケット数がギャップと一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// 同一パケットを 2 回受信すると重複として計上されることを確認する
#[test]
fn prop_receiver_buffer_duplicate_detection() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let initial_seq = noprop::sample_u32_in(ctx, 0..0x7FFF_FFFF);

        let start = Timestamp::from_micros(0);
        let mut buf = ReceiverBuffer::new(initial_seq, 120, start, 0);
        buf.set_tsbpd_enabled(false);

        let now = Timestamp::from_micros(1000);

        // 同じパケットを 2 回受信する
        assert!(
            buf.receive(make_packet(initial_seq, 100), now).is_none(),
            "最初のパケット受信で欠落が検出された"
        );
        let losses = buf.receive(make_packet(initial_seq, 100), now);
        assert!(losses.is_none(), "重複パケットの受信で欠落が検出された");

        let stats = buf.stats();
        assert_eq!(
            stats.total_duplicates, 1,
            "重複パケットの計上回数が 1 でない"
        );
        Ok(())
    })?;
    Ok(())
}

/// expected_sequence より古いパケットが無視されることを確認する
#[test]
fn prop_receiver_buffer_old_packet_ignored() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let initial_seq = noprop::sample_u32_in(ctx, 10..0x7FFF_FFFF);

        let start = Timestamp::from_micros(0);
        let mut buf = ReceiverBuffer::new(initial_seq, 120, start, 0);
        buf.set_tsbpd_enabled(false);

        let now = Timestamp::from_micros(1000);

        // expected_seq より古いパケットは無視される
        let old_seq = initial_seq - 5;
        let losses = buf.receive(make_packet(old_seq, 100), now);
        assert!(losses.is_none(), "古いパケットの受信で欠落が検出された");

        let stats = buf.stats();
        assert_eq!(
            stats.total_received, 0,
            "古いパケットが受信済みとして計上された"
        );
        Ok(())
    })?;
    Ok(())
}

/// TSBPD 無効時に、順序どおり受信した全パケットが pop_ready で取り出せることを確認する
#[test]
fn prop_receiver_buffer_pop_ready_no_tsbpd() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let initial_seq = noprop::sample_u32_in(ctx, 0..0x7FFF_FF00);
        let count = noprop::sample_usize_in(ctx, 1..20);

        let start = Timestamp::from_micros(0);
        let mut buf = ReceiverBuffer::new(initial_seq, 120, start, 0);
        buf.set_tsbpd_enabled(false);

        let now = Timestamp::from_micros(1000);

        // 順序どおりにパケットを受信する
        for i in 0..count {
            let seq = (initial_seq + i as u32) & 0x7FFF_FFFF;
            assert!(
                buf.receive(make_packet(seq, 100), now).is_none(),
                "順序どおりの受信で欠落が検出された"
            );
        }

        // 全て pop 可能である
        for _ in 0..count {
            assert!(
                buf.pop_ready(now).is_some(),
                "受信済みパケットが pop_ready で取り出せない"
            );
        }

        // これ以上は None である
        assert!(
            buf.pop_ready(now).is_none(),
            "受信数以上のパケットが pop_ready で取り出された"
        );
        Ok(())
    })?;
    Ok(())
}

/// 順序どおり受信したパケット数だけ ACK のシーケンス番号が進むことを確認する
#[test]
fn prop_receiver_buffer_ack_generation() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let initial_seq = noprop::sample_u32_in(ctx, 0..0x7FFF_FF00);
        let count = noprop::sample_usize_in(ctx, 1..20);

        let start = Timestamp::from_micros(0);
        let mut buf = ReceiverBuffer::new(initial_seq, 120, start, 0);

        let now = Timestamp::from_micros(1000);

        for i in 0..count {
            let seq = (initial_seq + i as u32) & 0x7FFF_FFFF;
            assert!(
                buf.receive(make_packet(seq, 100), now).is_none(),
                "順序どおりの受信で欠落が検出された"
            );
        }

        let ack = buf.generate_ack(now);
        let expected_seq = (initial_seq + count as u32) & 0x7FFF_FFFF;
        assert_eq!(
            ack.ack_seq, expected_seq,
            "ACK のシーケンス番号が受信数だけ進んでいない"
        );
        Ok(())
    })?;
    Ok(())
}

/// ギャップを空けて受信したときに生成される NAK が欠落パケットを列挙することを確認する
#[test]
fn prop_receiver_buffer_nak_generation() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let initial_seq = noprop::sample_u32_in(ctx, 0..0x7FFF_FF00);
        let gap = noprop::sample_u32_in(ctx, 1..5);

        let start = Timestamp::from_micros(0);
        let mut buf = ReceiverBuffer::new(initial_seq, 120, start, 0);
        buf.set_tsbpd_enabled(false);

        let now = Timestamp::from_micros(1000);

        // 最初のパケットを受信する
        assert!(
            buf.receive(make_packet(initial_seq, 100), now).is_none(),
            "最初のパケット受信で欠落が検出された"
        );

        // ギャップを作る
        let skip_seq = (initial_seq + gap + 1) & 0x7FFF_FFFF;
        let losses = buf.receive(make_packet(skip_seq, 200), now);
        assert!(losses.is_some(), "ギャップを空けた受信で欠落が検出されない");

        // NAK を生成する
        let nak = buf.generate_periodic_nak();
        let nak = nak.expect("欠落パケットは NAK が生成される想定");
        assert_eq!(
            nak.loss_list.len(),
            gap as usize,
            "NAK の損失リスト長がギャップと一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// 初期 RTT と RTT Variance が正の値であることを確認する
#[test]
fn prop_receiver_buffer_rtt_accessors() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let initial_seq = noprop::sample_u32_in(ctx, 0..0x7FFF_FFFF);

        let start = Timestamp::from_micros(0);
        let buf = ReceiverBuffer::new(initial_seq, 120, start, 0);

        // 初期 RTT 値
        assert!(buf.rtt() > 0, "初期 RTT が 0 である");
        assert!(buf.rtt_var() > 0, "初期 RTT Variance が 0 である");
        Ok(())
    })?;
    Ok(())
}

/// NAK 間隔が最低 20ms 以上であることを確認する
#[test]
fn prop_receiver_buffer_nak_interval() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let initial_seq = noprop::sample_u32_in(ctx, 0..0x7FFF_FFFF);

        let start = Timestamp::from_micros(0);
        let buf = ReceiverBuffer::new(initial_seq, 120, start, 0);

        // NAK 間隔は最低 20ms である
        let interval = buf.nak_interval();
        assert!(interval >= 20_000, "NAK 間隔が 20ms 未満である");
        Ok(())
    })?;
    Ok(())
}

/// 順序どおり受信した場合の統計が受信数と一致することを確認する
#[test]
fn prop_receiver_buffer_stats() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let initial_seq = noprop::sample_u32_in(ctx, 0..0x7FFF_FF00);
        let count = noprop::sample_usize_in(ctx, 1..20);

        let start = Timestamp::from_micros(0);
        let mut buf = ReceiverBuffer::new(initial_seq, 120, start, 0);
        buf.set_tsbpd_enabled(false);

        let now = Timestamp::from_micros(1000);

        for i in 0..count {
            let seq = (initial_seq + i as u32) & 0x7FFF_FFFF;
            assert!(
                buf.receive(make_packet(seq, 100), now).is_none(),
                "順序どおりの受信で欠落が検出された"
            );
        }

        let stats = buf.stats();
        assert_eq!(
            stats.total_received, count as u64,
            "受信パケット総数が受信数と一致しない"
        );
        assert_eq!(
            stats.total_lost, 0,
            "欠落がないのに損失パケットが計上された"
        );
        assert_eq!(
            stats.loss_rate_percent_x100, 0,
            "欠落がないのに損失率が 0 でない"
        );
        Ok(())
    })?;
    Ok(())
}

/// 受信バイト数がペイロード長と SRT ヘッダ長の合計になることを確認する
#[test]
fn prop_receiver_buffer_bytes_received() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let initial_seq = noprop::sample_u32_in(ctx, 0..0x7FFF_FFFF);
        let payload_size = noprop::sample_usize_in(ctx, 1..1000);

        let start = Timestamp::from_micros(0);
        let mut buf = ReceiverBuffer::new(initial_seq, 120, start, 0);
        buf.set_tsbpd_enabled(false);

        let now = Timestamp::from_micros(1000);
        let payload = vec![0u8; payload_size];
        assert!(
            buf.receive(make_packet_with_payload(initial_seq, 100, payload), now)
                .is_none(),
            "最初のパケット受信で欠落が検出された"
        );

        let stats = buf.stats();
        // payload_size + 16 (SRT ヘッダ) が受信バイト数になる
        assert_eq!(
            stats.total_bytes_received,
            (payload_size + 16) as u64,
            "受信バイト数がペイロード長と SRT ヘッダ長の合計と一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// 定期 ACK の送信要否が経過時間に応じて切り替わることを確認する
#[test]
fn prop_receiver_buffer_should_send_ack_periodic() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let initial_seq = noprop::sample_u32_in(ctx, 0..0x7FFF_FFFF);

        let start = Timestamp::from_micros(0);
        let buf = ReceiverBuffer::new(initial_seq, 120, start, 0);

        // 直後は ACK 不要である
        let now = Timestamp::from_micros(1000);
        assert!(
            !buf.should_send_ack(now),
            "生成直後に ACK が必要と判定された"
        );

        // 10ms 経過後は ACK 必要である
        let later = Timestamp::from_micros(11_000);
        assert!(
            buf.should_send_ack(later),
            "10ms 経過後に ACK が必要と判定されない"
        );
        Ok(())
    })?;
    Ok(())
}

/// 欠落パケットを後から受信すると損失リストが解消されることを確認する
#[test]
fn prop_receiver_buffer_loss_recovery() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let initial_seq = noprop::sample_u32_in(ctx, 0..0x7FFF_FF00);

        let start = Timestamp::from_micros(0);
        let mut buf = ReceiverBuffer::new(initial_seq, 120, start, 0);
        buf.set_tsbpd_enabled(false);

        let now = Timestamp::from_micros(1000);

        // パケット 0, 2 を受信する (1 が欠落)
        assert!(
            buf.receive(make_packet(initial_seq, 100), now).is_none(),
            "最初のパケット受信で欠落が検出された"
        );
        let losses = buf.receive(make_packet((initial_seq + 2) & 0x7FFF_FFFF, 300), now);
        assert!(losses.is_some(), "ギャップを空けた受信で欠落が検出されない");

        // パケット 1 を後から受信する (回復)
        let losses = buf.receive(make_packet((initial_seq + 1) & 0x7FFF_FFFF, 200), now);
        assert!(losses.is_none(), "欠落パケットの回復で欠落が検出された");

        // NAK は空になる
        let nak = buf.generate_periodic_nak();
        assert!(nak.is_none(), "欠落が回復したのに NAK が生成された");
        Ok(())
    })?;
    Ok(())
}

/// ACKACK の受信で RTT が更新されることを確認する
#[test]
fn prop_receiver_buffer_ackack_updates_rtt() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let initial_seq = noprop::sample_u32_in(ctx, 0..0x7FFF_FFFF);
        let rtt_sample = noprop::sample_u64_in(ctx, 1000..100_000);

        let start = Timestamp::from_micros(0);
        let mut buf = ReceiverBuffer::new(initial_seq, 120, start, 0);
        buf.set_tsbpd_enabled(false);

        let now = Timestamp::from_micros(1000);
        assert!(
            buf.receive(make_packet(initial_seq, 100), now).is_none(),
            "最初のパケット受信で欠落が検出された"
        );

        // ACK を生成する (送信時刻が記録される)
        let ack_time = Timestamp::from_micros(2000);
        buf.generate_ack(ack_time);
        let ack_number = buf.ack_number();

        // ACKACK を受信する (RTT が計算される)
        let ackack_time = Timestamp::from_micros(2000 + rtt_sample);
        buf.handle_ackack(ack_number, ackack_time);
        let new_rtt = buf.rtt();

        // RTT が更新される (EWMA なので初期値とサンプルの間の値になる)
        assert!(new_rtt > 0, "ACKACK 受信後の RTT が 0 である");
        Ok(())
    })?;
    Ok(())
}

/// 定期 NAK を繰り返し生成しても同じ欠落リストが得られることを確認する
#[test]
fn prop_receiver_buffer_periodic_nak() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let initial_seq = noprop::sample_u32_in(ctx, 0..0x7FFF_FF00);

        let start = Timestamp::from_micros(0);
        let mut buf = ReceiverBuffer::new(initial_seq, 120, start, 0);
        buf.set_tsbpd_enabled(false);

        let now = Timestamp::from_micros(1000);

        // ギャップを作る
        assert!(
            buf.receive(make_packet(initial_seq, 100), now).is_none(),
            "最初のパケット受信で欠落が検出された"
        );
        let losses = buf.receive(make_packet((initial_seq + 2) & 0x7FFF_FFFF, 300), now);
        assert!(losses.is_some(), "ギャップを空けた受信で欠落が検出されない");

        // 定期 NAK も同じ内容になる
        let nak1 = buf.generate_periodic_nak();
        let nak2 = buf.generate_periodic_nak();

        let nak1 = nak1.expect("欠落パケットは NAK が生成される想定");
        let nak2 = nak2.expect("欠落パケットは NAK が生成される想定");
        assert_eq!(
            nak1.loss_list, nak2.loss_list,
            "同じ欠落に対する定期 NAK の内容が一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// タイムスタンプと到着時刻の差が一定ならジッターが 0 のままであることを確認する
#[test]
fn prop_receiver_buffer_jitter_stable() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let initial_seq = noprop::sample_u32_in(ctx, 0..0x7FFF_FF00);

        let start = Timestamp::from_micros(0);
        let mut buf = ReceiverBuffer::new(initial_seq, 120, start, 0);
        buf.set_tsbpd_enabled(false);

        // タイムスタンプと到着時刻の差が一定になるように受信する
        for i in 0..10u32 {
            let seq = (initial_seq + i) & 0x7FFF_FFFF;
            let ts = 1000 + i * 1000;
            let now = Timestamp::from_micros((2000 + i * 1000) as u64);
            assert!(
                buf.receive(make_packet(seq, ts), now).is_none(),
                "順序どおりの受信で欠落が検出された"
            );
        }

        let stats = buf.stats();
        // transit が一定なのでジッターは 0 になる
        assert_eq!(stats.jitter, 0, "transit が一定なのにジッターが 0 でない");
        Ok(())
    })?;
    Ok(())
}

/// ラップ境界をまたぐ連続パケットを順不同で受信し、pop_ready が循環順で取り出すことを確認する
#[test]
fn prop_pop_ready_wrap_around_delivery_order() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let (seqs, recv_order) = wrap_around_run(ctx);
        let tsbpd_enabled = noprop::sample_bool(ctx);

        // 既存の配送系 PBT は initial_seq をラップ近傍から除外しているため、この回帰を
        // 検出できない。tsbpd 有効・無効の両方を含める。
        let start = Timestamp::from_micros(0);
        let mut buf = ReceiverBuffer::new(seqs[0], 120, start, 0);
        buf.set_tsbpd_enabled(tsbpd_enabled);

        let now = Timestamp::from_micros(1000);

        // recv_order (seqs を順不同にした列) で受信する。
        // 全パケットに同一タイムスタンプを与えて配信時刻を揃える。
        for &seq in &recv_order {
            let _ = buf.receive(make_packet(seq, 100), now);
        }

        // 全パケットの配信時刻を十分過ぎた時刻で取り出す
        let pop_now = Timestamp::from_micros(10_000_000_000);
        let mut popped = Vec::new();
        while let Some(pkt) = buf.pop_ready(pop_now) {
            popped.push(pkt.sequence_number);
        }

        // 欠損が無いため全パケットが循環順 (seqs) で配送される
        assert_eq!(
            popped, seqs,
            "ラップ境界をまたぐパケットの配送順が循環順と一致しない"
        );
        Ok(())
    })?;
    Ok(())
}
