//! SRT パケットのプロパティベーステスト

use noprop::TestResult;
use shiguredo_srt::srt_packet::{
    ControlPacket, ControlType, DataPacket, PacketPosition, SRT_HEADER_SIZE, SrtPacket,
};

/// 任意のデータパケットを生成する
///
/// シーケンス番号は 31 ビット、暗号化キーフラグは 2 ビット、メッセージ番号は
/// 26 ビットの範囲に制限する。これらはエンコード時に切り詰められるフィールド
/// であり、移行前の実装と同じ生成範囲に合わせている。
fn sample_data_packet(ctx: &mut noprop::TestCaseContext) -> DataPacket {
    // シーケンス番号は 31 ビットなので、生成値の最上位ビットを落とす
    let sequence_number = noprop::sample_u32(ctx) & 0x7FFF_FFFF;
    let position = noprop::sample_choice(
        ctx,
        &[
            PacketPosition::Single,
            PacketPosition::First,
            PacketPosition::Middle,
            PacketPosition::Last,
        ],
    );
    let order_flag = noprop::sample_bool(ctx);
    // 暗号化キーフラグは 2 ビットなので、生成値を 0 以上 3 以下に制限する
    let encryption_flag = noprop::sample_u8(ctx) & 0b11;
    let retransmitted = noprop::sample_bool(ctx);
    // メッセージ番号は 26 ビットなので、生成値の上位 6 ビットを落とす
    let message_number = noprop::sample_u32(ctx) & 0x03FF_FFFF;
    let timestamp = noprop::sample_u32(ctx);
    let dest_socket_id = noprop::sample_u32(ctx);
    // ペイロード長は移行前の実装と同じ 0 以上 1400 未満とする
    let payload_len = noprop::sample_usize_in(ctx, 0..1400);
    let payload = noprop::sample_bytes_vec(ctx, payload_len);

    DataPacket {
        sequence_number,
        position,
        order_flag,
        encryption_flag,
        retransmitted,
        message_number,
        timestamp,
        dest_socket_id,
        payload,
    }
}

/// 任意の制御パケットを生成する
///
/// 制御タイプはラウンドトリップの対象になる 5 種類から選び、制御情報の長さは
/// 移行前の実装と同じ 0 以上 1000 未満とする。
fn sample_control_packet(ctx: &mut noprop::TestCaseContext) -> ControlPacket {
    let control_type = noprop::sample_choice(
        ctx,
        &[
            ControlType::Keepalive,
            ControlType::AckAck,
            ControlType::Shutdown,
            ControlType::DropReq,
            ControlType::PeerError,
        ],
    );
    let subtype = noprop::sample_u16(ctx);
    let type_specific_info = noprop::sample_u32(ctx);
    let timestamp = noprop::sample_u32(ctx);
    let dest_socket_id = noprop::sample_u32(ctx);
    // 制御情報の長さは移行前の実装と同じ 0 以上 1000 未満とする
    let control_info_len = noprop::sample_usize_in(ctx, 0..1000);
    let control_info = noprop::sample_bytes_vec(ctx, control_info_len);

    ControlPacket {
        control_type,
        subtype,
        type_specific_info,
        timestamp,
        dest_socket_id,
        control_info,
    }
}

/// データパケットがエンコードとデコードのラウンドトリップで元の値に戻ることを確認する
#[test]
fn prop_data_packet_roundtrip() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let packet = sample_data_packet(ctx);
        let mut buf = Vec::new();
        packet.encode(&mut buf);

        let decoded =
            SrtPacket::decode(&buf).expect("エンコード済みパケットのデコードは成功する想定");

        match decoded {
            SrtPacket::Data(decoded_packet) => {
                assert_eq!(
                    packet.sequence_number, decoded_packet.sequence_number,
                    "シーケンス番号がラウンドトリップで一致しない"
                );
                assert_eq!(
                    packet.position, decoded_packet.position,
                    "パケット位置フラグがラウンドトリップで一致しない"
                );
                assert_eq!(
                    packet.order_flag, decoded_packet.order_flag,
                    "順序フラグがラウンドトリップで一致しない"
                );
                assert_eq!(
                    packet.encryption_flag, decoded_packet.encryption_flag,
                    "暗号化キーフラグがラウンドトリップで一致しない"
                );
                assert_eq!(
                    packet.retransmitted, decoded_packet.retransmitted,
                    "再送信フラグがラウンドトリップで一致しない"
                );
                assert_eq!(
                    packet.message_number, decoded_packet.message_number,
                    "メッセージ番号がラウンドトリップで一致しない"
                );
                assert_eq!(
                    packet.timestamp, decoded_packet.timestamp,
                    "タイムスタンプがラウンドトリップで一致しない"
                );
                assert_eq!(
                    packet.dest_socket_id, decoded_packet.dest_socket_id,
                    "宛先ソケット ID がラウンドトリップで一致しない"
                );
                assert_eq!(
                    packet.payload, decoded_packet.payload,
                    "ペイロードがラウンドトリップで一致しない"
                );
            }
            _ => panic!("データパケットとしてデコードされる想定"),
        }
        Ok(())
    })?;
    Ok(())
}

/// 制御パケットがエンコードとデコードのラウンドトリップで元の値に戻ることを確認する
#[test]
fn prop_control_packet_roundtrip() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let packet = sample_control_packet(ctx);
        let mut buf = Vec::new();
        packet.encode(&mut buf);

        let decoded =
            SrtPacket::decode(&buf).expect("エンコード済みパケットのデコードは成功する想定");

        match decoded {
            SrtPacket::Control(decoded_packet) => {
                assert_eq!(
                    packet.control_type, decoded_packet.control_type,
                    "制御タイプがラウンドトリップで一致しない"
                );
                assert_eq!(
                    packet.subtype, decoded_packet.subtype,
                    "サブタイプがラウンドトリップで一致しない"
                );
                assert_eq!(
                    packet.type_specific_info, decoded_packet.type_specific_info,
                    "タイプ固有情報がラウンドトリップで一致しない"
                );
                assert_eq!(
                    packet.timestamp, decoded_packet.timestamp,
                    "タイムスタンプがラウンドトリップで一致しない"
                );
                assert_eq!(
                    packet.dest_socket_id, decoded_packet.dest_socket_id,
                    "宛先ソケット ID がラウンドトリップで一致しない"
                );
                assert_eq!(
                    packet.control_info, decoded_packet.control_info,
                    "制御情報がラウンドトリップで一致しない"
                );
            }
            _ => panic!("制御パケットとしてデコードされる想定"),
        }
        Ok(())
    })?;
    Ok(())
}

/// ヘッダサイズ未満のデータがデコードエラーになることを確認する
#[test]
fn prop_packet_decode_invalid_data() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        // ヘッダサイズ未満の長さだけを生成する
        let len = noprop::sample_usize_in(ctx, 0..SRT_HEADER_SIZE);
        let data = noprop::sample_bytes_vec(ctx, len);
        let result = SrtPacket::decode(&data);
        if data.len() < SRT_HEADER_SIZE {
            assert!(
                result.is_err(),
                "16 バイト未満のデータのデコードはエラーになる想定"
            );
        }
        Ok(())
    })?;
    Ok(())
}

/// DataPacket::new がフィールドを設定し、ビット幅に合わせて値をマスクすることを確認する
#[test]
fn prop_data_packet_new() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let seq = noprop::sample_u32(ctx);
        let msg = noprop::sample_u32(ctx);
        let ts = noprop::sample_u32(ctx);
        let sock_id = noprop::sample_u32(ctx);
        let payload_len = noprop::sample_usize_in(ctx, 0..1000);
        let payload = vec![0u8; payload_len];
        let packet = DataPacket::new(seq, msg, ts, sock_id, payload.clone());

        // sequence_number は 31 ビットにマスクされる
        assert_eq!(
            packet.sequence_number,
            seq & 0x7FFF_FFFF,
            "シーケンス番号は 31 ビットにマスクされる想定"
        );
        // message_number は 26 ビットにマスクされる
        assert_eq!(
            packet.message_number,
            msg & 0x03FF_FFFF,
            "メッセージ番号は 26 ビットにマスクされる想定"
        );
        assert_eq!(packet.timestamp, ts, "タイムスタンプが設定されていない");
        assert_eq!(
            packet.dest_socket_id, sock_id,
            "宛先ソケット ID が設定されていない"
        );
        assert_eq!(packet.payload, payload, "ペイロードが設定されていない");
        assert_eq!(
            packet.position,
            PacketPosition::Single,
            "パケット位置は単一パケットになる想定"
        );
        assert!(!packet.order_flag, "順序フラグは false になる想定");
        assert_eq!(packet.encryption_flag, 0, "暗号化キーフラグは 0 になる想定");
        assert!(!packet.retransmitted, "再送信フラグは false になる想定");
        Ok(())
    })?;
    Ok(())
}

/// データパケットのエンコード後サイズがヘッダサイズとペイロード長の和になることを確認する
#[test]
fn prop_data_packet_encoded_size() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let packet = sample_data_packet(ctx);
        let size = packet.encoded_size();
        assert_eq!(
            size,
            SRT_HEADER_SIZE + packet.payload.len(),
            "エンコード後サイズがヘッダサイズとペイロード長の和になっていない"
        );

        // 実際にエンコードしたサイズと一致することを確認する
        let mut buf = Vec::new();
        packet.encode(&mut buf);
        assert_eq!(
            buf.len(),
            size,
            "実際にエンコードしたサイズが encoded_size と一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// ControlPacket::new がフィールドを初期化することを確認する
#[test]
fn prop_control_packet_new() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let ts = noprop::sample_u32(ctx);
        let sock_id = noprop::sample_u32(ctx);
        let packet = ControlPacket::new(ControlType::Keepalive, ts, sock_id);

        assert_eq!(
            packet.control_type,
            ControlType::Keepalive,
            "制御タイプが設定されていない"
        );
        assert_eq!(packet.subtype, 0, "サブタイプは 0 になる想定");
        assert_eq!(
            packet.type_specific_info, 0,
            "タイプ固有情報は 0 になる想定"
        );
        assert_eq!(packet.timestamp, ts, "タイムスタンプが設定されていない");
        assert_eq!(
            packet.dest_socket_id, sock_id,
            "宛先ソケット ID が設定されていない"
        );
        assert!(packet.control_info.is_empty(), "制御情報は空になる想定");
        Ok(())
    })?;
    Ok(())
}

/// 制御パケットのエンコード後サイズがヘッダサイズと制御情報長の和になることを確認する
#[test]
fn prop_control_packet_encoded_size() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let packet = sample_control_packet(ctx);
        let size = packet.encoded_size();
        assert_eq!(
            size,
            SRT_HEADER_SIZE + packet.control_info.len(),
            "エンコード後サイズがヘッダサイズと制御情報長の和になっていない"
        );

        // 実際にエンコードしたサイズと一致することを確認する
        let mut buf = Vec::new();
        packet.encode(&mut buf);
        assert_eq!(
            buf.len(),
            size,
            "実際にエンコードしたサイズが encoded_size と一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// SrtPacket::Data のエンコード結果がデータパケットの直接エンコードと一致することを確認する
#[test]
fn prop_srt_packet_encode_data() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let packet = sample_data_packet(ctx);
        let srt_packet = SrtPacket::Data(packet.clone());
        let mut buf = Vec::new();
        srt_packet.encode(&mut buf);

        // 直接エンコードした結果と比較する
        let mut direct_buf = Vec::new();
        packet.encode(&mut direct_buf);
        assert_eq!(
            buf, direct_buf,
            "SrtPacket::Data のエンコード結果が直接エンコードと一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// SrtPacket::Control のエンコード結果が制御パケットの直接エンコードと一致することを確認する
#[test]
fn prop_srt_packet_encode_control() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let packet = sample_control_packet(ctx);
        let srt_packet = SrtPacket::Control(packet.clone());
        let mut buf = Vec::new();
        srt_packet.encode(&mut buf);

        // 直接エンコードした結果と比較する
        let mut direct_buf = Vec::new();
        packet.encode(&mut direct_buf);
        assert_eq!(
            buf, direct_buf,
            "SrtPacket::Control のエンコード結果が直接エンコードと一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// パケット位置フラグがビット列とのラウンドトリップで元の値に戻ることを確認する
#[test]
fn prop_packet_position_roundtrip() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        // 2 ビットで表現できる 0 以上 4 未満の値だけを生成する
        let bits = noprop::sample_u8_in(ctx, 0..4);
        let position = PacketPosition::from_bits(bits);
        let encoded = position.to_bits();
        let decoded = PacketPosition::from_bits(encoded);
        assert_eq!(
            position, decoded,
            "パケット位置フラグのラウンドトリップが一致しない"
        );
        Ok(())
    })?;
    Ok(())
}
