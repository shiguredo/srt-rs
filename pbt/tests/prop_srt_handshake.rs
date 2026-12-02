//! SRT ハンドシェイクのプロパティベーステスト

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use noprop::TestResult;
use shiguredo_srt::crypto::{KeyFlag, KeyLength};
use shiguredo_srt::srt_handshake::{
    ExtensionType, HandshakeExtension, HandshakePacket, HandshakeType, KmError, KmMessage,
};
use shiguredo_srt::srt_packet::{ControlPacket, ControlType};

/// ストリーム ID に使用できる文字の一覧
///
/// 元の生成範囲 `[a-zA-Z0-9_#!:=/,.-]{0,100}` の文字集合をそのまま使う
const STREAM_ID_CHARS: &[u8] =
    b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_#!:=/,.-";

/// HandshakeType のいずれかを生成する
fn sample_handshake_type(ctx: &mut noprop::TestCaseContext) -> HandshakeType {
    noprop::sample_choice(
        ctx,
        &[
            HandshakeType::Done,
            HandshakeType::Induction,
            HandshakeType::Conclusion,
            HandshakeType::Agreement,
            HandshakeType::Waveahand,
        ],
    )
}

/// 有効な HandshakeType に対応しない u32 を生成する
fn sample_invalid_handshake_type(ctx: &mut noprop::TestCaseContext) -> u32 {
    // 有効値は 5 個だけなので、棄却による再抽選はほぼ初回で成功する
    noprop::sample_with_rejection(ctx, 64, |ctx| {
        let value = noprop::sample_u32(ctx);
        (!matches!(
            value,
            0xFFFF_FFFD | 0xFFFF_FFFE | 0xFFFF_FFFF | 0x0000_0000 | 0x0000_0001
        ))
        .then_some(value)
    })
}

/// 有効な ExtensionType に対応しない u16 を生成する
fn sample_invalid_extension_type(ctx: &mut noprop::TestCaseContext) -> u16 {
    // 有効値は 1..=8 の 8 個だけなので、棄却による再抽選はほぼ初回で成功する
    noprop::sample_with_rejection(ctx, 64, |ctx| {
        let value = noprop::sample_u16(ctx);
        (!(1..=8).contains(&value)).then_some(value)
    })
}

/// HandshakePacket の生成 (IPv4)
fn sample_handshake_packet_ipv4(ctx: &mut noprop::TestCaseContext) -> HandshakePacket {
    let version = noprop::sample_u32(ctx);
    let encryption_field = noprop::sample_u16(ctx);
    let extension_field = noprop::sample_u16(ctx);
    // initial_packet_seq は 31 ビット
    let initial_packet_seq = noprop::sample_u32(ctx) & 0x7FFF_FFFF;
    // mtu は 100 以上
    let mtu = noprop::sample_u32(ctx).max(100);
    // flow_window は 32 以上
    let flow_window = noprop::sample_u32(ctx).max(32);
    let handshake_type = sample_handshake_type(ctx);
    let socket_id = noprop::sample_u32(ctx);
    let syn_cookie = noprop::sample_u32(ctx);
    let ip_bytes: [u8; 4] = noprop::sample_bytes(ctx);
    HandshakePacket {
        version,
        encryption_field,
        extension_field,
        initial_packet_seq,
        mtu,
        flow_window,
        handshake_type,
        socket_id,
        syn_cookie,
        peer_ip: IpAddr::V4(Ipv4Addr::new(
            ip_bytes[0],
            ip_bytes[1],
            ip_bytes[2],
            ip_bytes[3],
        )),
        extensions: Vec::new(),
    }
}

/// HandshakePacket の生成 (IPv6)
fn sample_handshake_packet_ipv6(ctx: &mut noprop::TestCaseContext) -> HandshakePacket {
    let version = noprop::sample_u32(ctx);
    let encryption_field = noprop::sample_u16(ctx);
    let extension_field = noprop::sample_u16(ctx);
    // initial_packet_seq は 31 ビット
    let initial_packet_seq = noprop::sample_u32(ctx) & 0x7FFF_FFFF;
    // mtu は 100 以上
    let mtu = noprop::sample_u32(ctx).max(100);
    // flow_window は 32 以上
    let flow_window = noprop::sample_u32(ctx).max(32);
    let handshake_type = sample_handshake_type(ctx);
    let socket_id = noprop::sample_u32(ctx);
    let syn_cookie = noprop::sample_u32(ctx);
    let ip_bytes: [u8; 16] = noprop::sample_bytes(ctx);
    HandshakePacket {
        version,
        encryption_field,
        extension_field,
        initial_packet_seq,
        mtu,
        flow_window,
        handshake_type,
        socket_id,
        syn_cookie,
        peer_ip: IpAddr::V6(Ipv6Addr::from(ip_bytes)),
        extensions: Vec::new(),
    }
}

/// KmMessage の生成
fn sample_km_message(ctx: &mut noprop::TestCaseContext) -> KmMessage {
    let key_flag = noprop::sample_choice(ctx, &[KeyFlag::Even, KeyFlag::Odd]);
    let key_length = noprop::sample_choice(ctx, &[KeyLength::Aes128, KeyLength::Aes256]);
    let salt: [u8; 16] = noprop::sample_bytes(ctx);
    // wrapped_key のサイズは鍵長 + 8 バイト
    let wrapped_key_len = key_length.len() + 8;
    let wrapped_key = noprop::sample_bytes_vec(ctx, wrapped_key_len);
    KmMessage::new(key_flag, key_length, salt, wrapped_key)
}

/// Stream ID 文字列の生成
///
/// 文字集合と長さの範囲は元の生成範囲 `[a-zA-Z0-9_#!:=/,.-]{0,100}` に合わせる
fn sample_stream_id(ctx: &mut noprop::TestCaseContext) -> String {
    let len = noprop::sample_usize_in(ctx, 0..=100);
    let mut stream_id = String::new();
    for _ in 0..len {
        stream_id.push(noprop::sample_choice(ctx, STREAM_ID_CHARS) as char);
    }
    stream_id
}

/// Congestion control 名の生成
fn sample_congestion_name(ctx: &mut noprop::TestCaseContext) -> String {
    noprop::sample_choice(ctx, &["live", "file"]).to_string()
}

/// HandshakePacket のラウンドトリップ (IPv4) を確認する
#[test]
fn prop_handshake_packet_roundtrip_ipv4() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let packet = sample_handshake_packet_ipv4(ctx);
        let control_packet = packet.encode(1000, 0);
        let decoded = HandshakePacket::decode(&control_packet)
            .expect("エンコードしたハンドシェイクパケットのデコードは成功する想定");

        assert_eq!(
            packet.version, decoded.version,
            "IPv4 パケットの version がラウンドトリップで一致しない"
        );
        assert_eq!(
            packet.encryption_field, decoded.encryption_field,
            "IPv4 パケットの encryption_field がラウンドトリップで一致しない"
        );
        assert_eq!(
            packet.extension_field, decoded.extension_field,
            "IPv4 パケットの extension_field がラウンドトリップで一致しない"
        );
        assert_eq!(
            packet.initial_packet_seq, decoded.initial_packet_seq,
            "IPv4 パケットの initial_packet_seq がラウンドトリップで一致しない"
        );
        assert_eq!(
            packet.mtu, decoded.mtu,
            "IPv4 パケットの mtu がラウンドトリップで一致しない"
        );
        assert_eq!(
            packet.flow_window, decoded.flow_window,
            "IPv4 パケットの flow_window がラウンドトリップで一致しない"
        );
        assert_eq!(
            packet.handshake_type, decoded.handshake_type,
            "IPv4 パケットの handshake_type がラウンドトリップで一致しない"
        );
        assert_eq!(
            packet.socket_id, decoded.socket_id,
            "IPv4 パケットの socket_id がラウンドトリップで一致しない"
        );
        assert_eq!(
            packet.syn_cookie, decoded.syn_cookie,
            "IPv4 パケットの syn_cookie がラウンドトリップで一致しない"
        );
        assert_eq!(
            packet.peer_ip, decoded.peer_ip,
            "IPv4 パケットの peer_ip がラウンドトリップで一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// HandshakePacket のラウンドトリップ (IPv6) を確認する
#[test]
fn prop_handshake_packet_roundtrip_ipv6() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let packet = sample_handshake_packet_ipv6(ctx);
        let control_packet = packet.encode(1000, 0);
        let decoded = HandshakePacket::decode(&control_packet)
            .expect("エンコードしたハンドシェイクパケットのデコードは成功する想定");

        assert_eq!(
            packet.version, decoded.version,
            "IPv6 パケットの version がラウンドトリップで一致しない"
        );
        assert_eq!(
            packet.encryption_field, decoded.encryption_field,
            "IPv6 パケットの encryption_field がラウンドトリップで一致しない"
        );
        assert_eq!(
            packet.extension_field, decoded.extension_field,
            "IPv6 パケットの extension_field がラウンドトリップで一致しない"
        );
        assert_eq!(
            packet.initial_packet_seq, decoded.initial_packet_seq,
            "IPv6 パケットの initial_packet_seq がラウンドトリップで一致しない"
        );
        assert_eq!(
            packet.mtu, decoded.mtu,
            "IPv6 パケットの mtu がラウンドトリップで一致しない"
        );
        assert_eq!(
            packet.flow_window, decoded.flow_window,
            "IPv6 パケットの flow_window がラウンドトリップで一致しない"
        );
        assert_eq!(
            packet.handshake_type, decoded.handshake_type,
            "IPv6 パケットの handshake_type がラウンドトリップで一致しない"
        );
        assert_eq!(
            packet.socket_id, decoded.socket_id,
            "IPv6 パケットの socket_id がラウンドトリップで一致しない"
        );
        assert_eq!(
            packet.syn_cookie, decoded.syn_cookie,
            "IPv6 パケットの syn_cookie がラウンドトリップで一致しない"
        );
        assert_eq!(
            packet.peer_ip, decoded.peer_ip,
            "IPv6 パケットの peer_ip がラウンドトリップで一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// ハンドシェイク以外のパケットのデコードが失敗することを確認する
#[test]
fn prop_handshake_decode_non_handshake_packet() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let subtype = noprop::sample_u16(ctx);
        let type_specific_info = noprop::sample_u32(ctx);
        let timestamp = noprop::sample_u32(ctx);
        let dest_socket_id = noprop::sample_u32(ctx);

        let packet = ControlPacket {
            control_type: ControlType::Keepalive,
            subtype,
            type_specific_info,
            timestamp,
            dest_socket_id,
            control_info: Vec::new(),
        };

        let result = HandshakePacket::decode(&packet);
        assert!(
            result.is_err(),
            "ハンドシェイク以外のパケットのデコードは失敗する想定"
        );
        Ok(())
    })?;
    Ok(())
}

/// 有効な u32 から対応する HandshakeType が得られることを確認する
#[test]
fn prop_handshake_type_from_u32_valid() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let (value, expected) = noprop::sample_choice(
            ctx,
            &[
                (0xFFFF_FFFD_u32, HandshakeType::Done),
                (0xFFFF_FFFE, HandshakeType::Agreement),
                (0xFFFF_FFFF, HandshakeType::Conclusion),
                (0x0000_0000, HandshakeType::Waveahand),
                (0x0000_0001, HandshakeType::Induction),
            ],
        );

        assert_eq!(
            HandshakeType::from_u32(value),
            Some(expected),
            "有効な u32 と HandshakeType の対応が一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// 無効な u32 から HandshakeType が得られないことを確認する
#[test]
fn prop_handshake_type_from_u32_invalid() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let value = sample_invalid_handshake_type(ctx);

        assert_eq!(
            HandshakeType::from_u32(value),
            None,
            "無効な u32 から HandshakeType が生成された"
        );
        Ok(())
    })?;
    Ok(())
}

/// 有効な u16 から対応する ExtensionType が得られることを確認する
#[test]
fn prop_extension_type_from_u16_valid() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let (value, expected) = noprop::sample_choice(
            ctx,
            &[
                (1u16, ExtensionType::HsReq),
                (2, ExtensionType::HsRsp),
                (3, ExtensionType::KmReq),
                (4, ExtensionType::KmRsp),
                (5, ExtensionType::Sid),
                (6, ExtensionType::Congestion),
                (7, ExtensionType::Filter),
                (8, ExtensionType::Group),
            ],
        );

        assert_eq!(
            ExtensionType::from_u16(value),
            Some(expected),
            "有効な u16 と ExtensionType の対応が一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// 無効な u16 から ExtensionType が得られないことを確認する
#[test]
fn prop_extension_type_from_u16_invalid() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let value = sample_invalid_extension_type(ctx);

        assert_eq!(
            ExtensionType::from_u16(value),
            None,
            "無効な u16 から ExtensionType が生成された"
        );
        Ok(())
    })?;
    Ok(())
}

/// INDUCTION リクエストの生成内容とラウンドトリップを確認する
#[test]
fn prop_new_induction_request() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let socket_id = noprop::sample_u32(ctx);
        let packet = HandshakePacket::new_induction_request(socket_id);

        assert_eq!(
            packet.version, 4,
            "INDUCTION リクエストの version は 4 である想定"
        );
        assert_eq!(
            packet.encryption_field, 0,
            "INDUCTION リクエストの encryption_field は 0 である想定"
        );
        assert_eq!(
            packet.extension_field, 2,
            "INDUCTION リクエストの extension_field は 2 である想定"
        );
        assert_eq!(
            packet.initial_packet_seq, 0,
            "INDUCTION リクエストの initial_packet_seq は 0 である想定"
        );
        assert_eq!(
            packet.handshake_type,
            HandshakeType::Induction,
            "INDUCTION リクエストの handshake_type は Induction である想定"
        );
        assert_eq!(
            packet.socket_id, socket_id,
            "INDUCTION リクエストの socket_id が一致しない"
        );
        assert_eq!(
            packet.syn_cookie, 0,
            "INDUCTION リクエストの syn_cookie は 0 である想定"
        );

        // エンコード/デコードのラウンドトリップ
        let ctrl = packet.encode(0, 0);
        let decoded = HandshakePacket::decode(&ctrl)
            .expect("エンコードした INDUCTION リクエストのデコードは成功する想定");
        assert_eq!(
            decoded.socket_id, socket_id,
            "INDUCTION リクエストの socket_id がラウンドトリップで一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// INDUCTION レスポンスの生成内容とラウンドトリップを確認する
#[test]
fn prop_new_induction_response() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let socket_id = noprop::sample_u32(ctx);
        let syn_cookie = noprop::sample_u32(ctx);
        let encryption_field = noprop::sample_u16(ctx);
        let packet =
            HandshakePacket::new_induction_response(socket_id, syn_cookie, encryption_field);

        assert_eq!(
            packet.version, 5,
            "INDUCTION レスポンスの version は 5 である想定"
        );
        assert_eq!(
            packet.encryption_field, encryption_field,
            "INDUCTION レスポンスの encryption_field が一致しない"
        );
        assert_eq!(
            packet.extension_field, 0x4A17,
            "INDUCTION レスポンスの extension_field は SRT_MAGIC_CODE である想定"
        );
        assert_eq!(
            packet.handshake_type,
            HandshakeType::Induction,
            "INDUCTION レスポンスの handshake_type は Induction である想定"
        );
        assert_eq!(
            packet.socket_id, socket_id,
            "INDUCTION レスポンスの socket_id が一致しない"
        );
        assert_eq!(
            packet.syn_cookie, syn_cookie,
            "INDUCTION レスポンスの syn_cookie が一致しない"
        );

        // エンコード/デコードのラウンドトリップ
        let ctrl = packet.encode(0, 0);
        let decoded = HandshakePacket::decode(&ctrl)
            .expect("エンコードした INDUCTION レスポンスのデコードは成功する想定");
        assert_eq!(
            decoded.socket_id, socket_id,
            "INDUCTION レスポンスの socket_id がラウンドトリップで一致しない"
        );
        assert_eq!(
            decoded.syn_cookie, syn_cookie,
            "INDUCTION レスポンスの syn_cookie がラウンドトリップで一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// CONCLUSION リクエストの生成内容とラウンドトリップを確認する
#[test]
fn prop_new_conclusion_request() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let socket_id = noprop::sample_u32(ctx);
        let syn_cookie = noprop::sample_u32(ctx);
        let initial_packet_seq = noprop::sample_u32(ctx);
        let encryption_field = noprop::sample_u16(ctx);
        let has_encryption = noprop::sample_bool(ctx);
        let packet = HandshakePacket::new_conclusion_request(
            socket_id,
            syn_cookie,
            initial_packet_seq,
            encryption_field,
            has_encryption,
        );

        assert_eq!(
            packet.version, 5,
            "CONCLUSION リクエストの version は 5 である想定"
        );
        assert_eq!(
            packet.encryption_field, encryption_field,
            "CONCLUSION リクエストの encryption_field が一致しない"
        );
        assert_eq!(
            packet.handshake_type,
            HandshakeType::Conclusion,
            "CONCLUSION リクエストの handshake_type は Conclusion である想定"
        );
        assert_eq!(
            packet.socket_id, socket_id,
            "CONCLUSION リクエストの socket_id が一致しない"
        );
        assert_eq!(
            packet.syn_cookie, syn_cookie,
            "CONCLUSION リクエストの syn_cookie が一致しない"
        );

        // 暗号化の有無に応じた拡張フィールド
        let expected_extension_field = if has_encryption {
            // HSREQ と KMREQ の両方
            0x0001 | 0x0002
        } else {
            // HSREQ のみ
            0x0001
        };
        assert_eq!(
            packet.extension_field, expected_extension_field,
            "暗号化の有無に対応する CONCLUSION リクエストの拡張フィールドが設定されていない"
        );

        // ラウンドトリップ
        let ctrl = packet.encode(0, 0);
        let decoded = HandshakePacket::decode(&ctrl)
            .expect("エンコードした CONCLUSION リクエストのデコードは成功する想定");
        assert_eq!(
            decoded.socket_id, socket_id,
            "CONCLUSION リクエストの socket_id がラウンドトリップで一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// CONCLUSION レスポンスの生成内容を確認する
#[test]
fn prop_new_conclusion_response() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let socket_id = noprop::sample_u32(ctx);
        let syn_cookie = noprop::sample_u32(ctx);
        let initial_packet_seq = noprop::sample_u32(ctx);
        let encryption_field = noprop::sample_u16(ctx);
        let has_encryption = noprop::sample_bool(ctx);
        let packet = HandshakePacket::new_conclusion_response(
            socket_id,
            syn_cookie,
            initial_packet_seq,
            encryption_field,
            has_encryption,
        );

        assert_eq!(
            packet.version, 5,
            "CONCLUSION レスポンスの version は 5 である想定"
        );
        assert_eq!(
            packet.encryption_field, encryption_field,
            "CONCLUSION レスポンスの encryption_field が一致しない"
        );
        assert_eq!(
            packet.handshake_type,
            HandshakeType::Conclusion,
            "CONCLUSION レスポンスの handshake_type は Conclusion である想定"
        );
        assert_eq!(
            packet.socket_id, socket_id,
            "CONCLUSION レスポンスの socket_id が一致しない"
        );
        assert_eq!(
            packet.syn_cookie, syn_cookie,
            "CONCLUSION レスポンスの syn_cookie が一致しない"
        );

        // 暗号化の有無に応じた拡張フィールド
        let expected_extension_field = if has_encryption {
            // HSREQ と KMREQ の両方
            0x0001 | 0x0002
        } else {
            // HSREQ のみ
            0x0001
        };
        assert_eq!(
            packet.extension_field, expected_extension_field,
            "暗号化の有無に対応する CONCLUSION レスポンスの拡張フィールドが設定されていない"
        );
        Ok(())
    })?;
    Ok(())
}

/// HS 拡張のラウンドトリップを確認する
#[test]
fn prop_hs_extension_roundtrip() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let srt_version = noprop::sample_u32(ctx);
        let srt_flags = noprop::sample_u32(ctx);
        let tsbpd_delay = noprop::sample_u16(ctx);

        let mut packet = HandshakePacket::new_conclusion_request(1, 2, 3, 0, false);
        packet.add_hs_extension(srt_version, srt_flags, tsbpd_delay);

        let ctrl = packet.encode(1000, 0);
        let decoded = HandshakePacket::decode(&ctrl)
            .expect("エンコードした HS 拡張付きパケットのデコードは成功する想定");

        let ext = decoded
            .get_hs_extension()
            .expect("HS 拡張を持つパケットの想定");
        assert_eq!(
            ext.srt_version, srt_version,
            "HS 拡張の srt_version がラウンドトリップで一致しない"
        );
        assert_eq!(
            ext.srt_flags, srt_flags,
            "HS 拡張の srt_flags がラウンドトリップで一致しない"
        );
        assert_eq!(
            ext.recv_tsbpd_delay, tsbpd_delay,
            "HS 拡張の recv_tsbpd_delay がラウンドトリップで一致しない"
        );
        assert_eq!(
            ext.send_tsbpd_delay, tsbpd_delay,
            "HS 拡張の send_tsbpd_delay がラウンドトリップで一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// HS 応答拡張のラウンドトリップを確認する
#[test]
fn prop_hs_response_extension_roundtrip() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let srt_version = noprop::sample_u32(ctx);
        let srt_flags = noprop::sample_u32(ctx);
        let tsbpd_delay = noprop::sample_u16(ctx);

        let mut packet = HandshakePacket::new_conclusion_response(1, 2, 3, 0, false);
        packet.add_hs_response(srt_version, srt_flags, tsbpd_delay);

        let ctrl = packet.encode(1000, 0);
        let decoded = HandshakePacket::decode(&ctrl)
            .expect("エンコードした HS 応答拡張付きパケットのデコードは成功する想定");

        let ext = decoded
            .get_hs_extension()
            .expect("HS 応答拡張を持つパケットの想定");
        assert_eq!(
            ext.srt_version, srt_version,
            "HS 応答拡張の srt_version がラウンドトリップで一致しない"
        );
        assert_eq!(
            ext.srt_flags, srt_flags,
            "HS 応答拡張の srt_flags がラウンドトリップで一致しない"
        );
        assert_eq!(
            ext.recv_tsbpd_delay, tsbpd_delay,
            "HS 応答拡張の recv_tsbpd_delay がラウンドトリップで一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// KmMessage のラウンドトリップを確認する
#[test]
fn prop_km_message_roundtrip() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let km = sample_km_message(ctx);
        let encoded = km.encode();
        let decoded = KmMessage::decode(&encoded)
            .expect("エンコードした KM メッセージのデコードは成功する想定");

        assert_eq!(
            km.key_flag, decoded.key_flag,
            "KM メッセージの key_flag がラウンドトリップで一致しない"
        );
        assert_eq!(
            km.key_length, decoded.key_length,
            "KM メッセージの key_length がラウンドトリップで一致しない"
        );
        assert_eq!(
            km.salt, decoded.salt,
            "KM メッセージの salt がラウンドトリップで一致しない"
        );
        assert_eq!(
            km.wrapped_key, decoded.wrapped_key,
            "KM メッセージの wrapped_key がラウンドトリップで一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// KM リクエスト拡張のラウンドトリップを確認する
#[test]
fn prop_km_request_extension_roundtrip() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let km = sample_km_message(ctx);
        let mut packet = HandshakePacket::new_conclusion_request(1, 2, 3, 2, true);
        packet.add_km_request(&km);

        let ctrl = packet.encode(1000, 0);
        let decoded = HandshakePacket::decode(&ctrl)
            .expect("エンコードした KM リクエスト拡張付きパケットのデコードは成功する想定");

        let decoded_km = decoded
            .get_km_request()
            .expect("KM リクエスト拡張を持つパケットの想定")
            .expect("KM リクエスト拡張のデコードは成功する想定");

        assert_eq!(
            km.key_flag, decoded_km.key_flag,
            "KM リクエスト拡張の key_flag がラウンドトリップで一致しない"
        );
        assert_eq!(
            km.key_length, decoded_km.key_length,
            "KM リクエスト拡張の key_length がラウンドトリップで一致しない"
        );
        assert_eq!(
            km.salt, decoded_km.salt,
            "KM リクエスト拡張の salt がラウンドトリップで一致しない"
        );
        assert_eq!(
            km.wrapped_key, decoded_km.wrapped_key,
            "KM リクエスト拡張の wrapped_key がラウンドトリップで一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// KM 応答拡張のラウンドトリップを確認する
#[test]
fn prop_km_response_extension_roundtrip() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let km = sample_km_message(ctx);
        let mut packet = HandshakePacket::new_conclusion_response(1, 2, 3, 2, true);
        packet.add_km_response(&km);

        let ctrl = packet.encode(1000, 0);
        let decoded = HandshakePacket::decode(&ctrl)
            .expect("エンコードした KM 応答拡張付きパケットのデコードは成功する想定");

        let decoded_km = decoded
            .get_km_response()
            .expect("KM 応答拡張の取得は成功する想定")
            .expect("KM 応答拡張を持つパケットの想定");

        assert_eq!(
            km.key_flag, decoded_km.key_flag,
            "KM 応答拡張の key_flag がラウンドトリップで一致しない"
        );
        assert_eq!(
            km.key_length, decoded_km.key_length,
            "KM 応答拡張の key_length がラウンドトリップで一致しない"
        );
        assert_eq!(
            km.salt, decoded_km.salt,
            "KM 応答拡張の salt がラウンドトリップで一致しない"
        );
        assert_eq!(
            km.wrapped_key, decoded_km.wrapped_key,
            "KM 応答拡張の wrapped_key がラウンドトリップで一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// KM エラー拡張から対応する KmError が得られることを確認する
#[test]
fn prop_km_error_extension() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let error = noprop::sample_choice(
            ctx,
            &[
                KmError::Unsecured,
                KmError::NoSecret,
                KmError::BadSecret,
                KmError::BadCryptoMode,
            ],
        );
        let mut packet = HandshakePacket::new_conclusion_response(1, 2, 3, 0, true);
        packet.add_km_error(error);

        let ctrl = packet.encode(1000, 0);
        let decoded = HandshakePacket::decode(&ctrl)
            .expect("エンコードした KM エラー拡張付きパケットのデコードは成功する想定");

        let result = decoded.get_km_response();
        assert!(
            matches!(result, Err(e) if e == error),
            "KM エラー拡張から元のエラー種別が得られない"
        );
        Ok(())
    })?;
    Ok(())
}

/// 有効な u32 から対応する KmError が得られることを確認する
#[test]
fn prop_km_error_from_u32_valid() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let (value, expected) = noprop::sample_choice(
            ctx,
            &[
                (0u32, KmError::Unsecured),
                (3, KmError::NoSecret),
                (4, KmError::BadSecret),
                (5, KmError::BadCryptoMode),
            ],
        );

        assert_eq!(
            KmError::from_u32(value),
            Some(expected),
            "有効な u32 と KmError の対応が一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// 無効な u32 から KmError が得られないことを確認する
#[test]
fn prop_km_error_from_u32_invalid() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let value = noprop::sample_with_rejection(ctx, 64, |ctx| {
            let value = noprop::sample_u32(ctx);
            (!matches!(value, 0 | 3 | 4 | 5)).then_some(value)
        });

        assert_eq!(
            KmError::from_u32(value),
            None,
            "無効な u32 から KmError が生成された"
        );
        Ok(())
    })?;
    Ok(())
}

/// SID 拡張のラウンドトリップを確認する
#[test]
fn prop_sid_extension_roundtrip() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let stream_id = sample_stream_id(ctx);
        let mut packet = HandshakePacket::new_conclusion_request(1, 2, 3, 0, false);
        packet.add_sid_extension(&stream_id);

        let ctrl = packet.encode(1000, 0);
        let decoded = HandshakePacket::decode(&ctrl)
            .expect("エンコードした SID 拡張付きパケットのデコードは成功する想定");

        let decoded_sid = decoded
            .get_sid_extension()
            .expect("SID 拡張を持つパケットの想定");
        assert_eq!(
            stream_id, decoded_sid,
            "SID 拡張の stream_id がラウンドトリップで一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// Congestion 拡張のラウンドトリップを確認する
#[test]
fn prop_congestion_extension_roundtrip() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let cc_name = sample_congestion_name(ctx);
        let mut packet = HandshakePacket::new_conclusion_request(1, 2, 3, 0, false);
        packet.add_congestion_extension(&cc_name);

        let ctrl = packet.encode(1000, 0);
        let decoded = HandshakePacket::decode(&ctrl)
            .expect("エンコードした Congestion 拡張付きパケットのデコードは成功する想定");

        let decoded_cc = decoded
            .get_congestion_extension()
            .expect("Congestion 拡張を持つパケットの想定");
        assert_eq!(
            cc_name, decoded_cc,
            "Congestion 拡張の congestion control 名がラウンドトリップで一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// 複数の拡張を同時に付与した場合のラウンドトリップを確認する
#[test]
fn prop_multiple_extensions() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let srt_version = noprop::sample_u32(ctx);
        let srt_flags = noprop::sample_u32(ctx);
        let tsbpd_delay = noprop::sample_u16(ctx);
        let stream_id = sample_stream_id(ctx);
        let cc_name = sample_congestion_name(ctx);

        let mut packet = HandshakePacket::new_conclusion_request(1, 2, 3, 0, false);
        packet.add_hs_extension(srt_version, srt_flags, tsbpd_delay);
        packet.add_sid_extension(&stream_id);
        packet.add_congestion_extension(&cc_name);

        let ctrl = packet.encode(1000, 0);
        let decoded = HandshakePacket::decode(&ctrl)
            .expect("エンコードした複数拡張付きパケットのデコードは成功する想定");

        // HS 拡張
        let hs_ext = decoded
            .get_hs_extension()
            .expect("HS 拡張を持つパケットの想定");
        assert_eq!(
            hs_ext.srt_version, srt_version,
            "複数拡張時の HS 拡張の srt_version がラウンドトリップで一致しない"
        );

        // SID 拡張
        let sid = decoded
            .get_sid_extension()
            .expect("SID 拡張を持つパケットの想定");
        assert_eq!(
            sid, stream_id,
            "複数拡張時の SID 拡張の stream_id がラウンドトリップで一致しない"
        );

        // Congestion 拡張
        let cc = decoded
            .get_congestion_extension()
            .expect("Congestion 拡張を持つパケットの想定");
        assert_eq!(
            cc, cc_name,
            "複数拡張時の Congestion 拡張の congestion control 名がラウンドトリップで一致しない"
        );
        Ok(())
    })?;
    Ok(())
}

/// encryption_field に対応する鍵長が返ることを確認する
#[test]
fn prop_key_length_method() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let (encryption_field, expected) = noprop::sample_choice(
            ctx,
            &[
                (2u16, Some(KeyLength::Aes128)),
                (4, Some(KeyLength::Aes256)),
                (0, None),
                (1, None),
                (3, None),
                (5, None),
            ],
        );
        let packet = HandshakePacket::new_induction_response(1, 2, encryption_field);
        assert_eq!(
            packet.key_length(),
            expected,
            "encryption_field に対応する鍵長が返らない"
        );
        Ok(())
    })?;
    Ok(())
}

/// 不正な handshake_type を持つパケットのデコードが失敗することを確認する
#[test]
fn prop_decode_invalid_handshake_type() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let version = noprop::sample_u32(ctx);
        let encryption_field = noprop::sample_u16(ctx);
        let extension_field = noprop::sample_u16(ctx);
        let initial_packet_seq = noprop::sample_u32(ctx);
        let mtu = noprop::sample_u32(ctx);
        let flow_window = noprop::sample_u32(ctx);
        let invalid_type = sample_invalid_handshake_type(ctx);
        let socket_id = noprop::sample_u32(ctx);
        let syn_cookie = noprop::sample_u32(ctx);

        // 手動で不正な handshake_type を持つパケットを作成
        let mut control_info = Vec::new();
        control_info.extend_from_slice(&version.to_be_bytes());
        control_info.extend_from_slice(&encryption_field.to_be_bytes());
        control_info.extend_from_slice(&extension_field.to_be_bytes());
        control_info.extend_from_slice(&(initial_packet_seq & 0x7FFF_FFFF).to_be_bytes());
        control_info.extend_from_slice(&mtu.to_be_bytes());
        control_info.extend_from_slice(&flow_window.to_be_bytes());
        control_info.extend_from_slice(&invalid_type.to_be_bytes());
        control_info.extend_from_slice(&socket_id.to_be_bytes());
        control_info.extend_from_slice(&syn_cookie.to_be_bytes());
        // ピア IP (16 バイト)
        control_info.extend_from_slice(&[0u8; 16]);

        let packet = ControlPacket {
            control_type: ControlType::Handshake,
            subtype: 0,
            type_specific_info: 0,
            timestamp: 0,
            dest_socket_id: 0,
            control_info,
        };

        let result = HandshakePacket::decode(&packet);
        assert!(
            result.is_err(),
            "不正な handshake_type を持つパケットのデコードは失敗する想定"
        );
        Ok(())
    })?;
    Ok(())
}

/// 短いバッファを持つパケットのデコードが失敗することを確認する
#[test]
fn prop_decode_short_buffer() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let len = noprop::sample_usize_in(ctx, 0..48);
        let data = noprop::sample_bytes_vec(ctx, len);

        let packet = ControlPacket {
            control_type: ControlType::Handshake,
            subtype: 0,
            type_specific_info: 0,
            timestamp: 0,
            dest_socket_id: 0,
            control_info: data,
        };

        let result = HandshakePacket::decode(&packet);
        assert!(
            result.is_err(),
            "48 バイト未満の制御情報を持つハンドシェイクパケットのデコードは失敗する想定"
        );
        Ok(())
    })?;
    Ok(())
}

/// 不正な署名を持つ KmMessage のデコードが失敗することを確認する
#[test]
fn prop_km_message_decode_invalid_signature() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let version = noprop::sample_u8_in(ctx, 0u8..8);
        let packet_type = noprop::sample_u8_in(ctx, 0u8..16);
        let invalid_signature = noprop::sample_with_rejection(ctx, 64, |ctx| {
            let signature = noprop::sample_u16(ctx);
            (signature != 0x2029).then_some(signature)
        });
        let kk = noprop::sample_u8_in(ctx, 1u8..3);

        let mut data = vec![
            (version << 4) | packet_type,
            (invalid_signature >> 8) as u8,
            (invalid_signature & 0xFF) as u8,
            kk,
        ];
        // KEKI、暗号化方式、認証方式、ストリームカプセル化、resv2 が続き、
        // その後に resv3、salt 長、鍵長、salt が続く
        data.extend_from_slice(&[0u8; 4]); // KEKI (4 バイト)
        data.extend_from_slice(&[2, 0, 2, 0]); // 暗号化方式、認証方式、ストリームカプセル化、resv2
        data.extend_from_slice(&[0, 0, 4, 4]); // resv3、salt 長/4、鍵長/4
        data.extend_from_slice(&[0u8; 16]); // salt (16 バイト)
        data.extend_from_slice(&[0u8; 24]); // ラップ済み鍵

        let result = KmMessage::decode(&data);
        assert!(
            result.is_err(),
            "不正な署名を持つ KM メッセージのデコードは失敗する想定"
        );
        Ok(())
    })?;
    Ok(())
}

/// 不正な Salt 長を持つ KmMessage のデコードが失敗することを確認する
#[test]
fn prop_km_message_decode_invalid_salt_length() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        // 0, 1, 2, 3 → 実際のサイズは 0, 4, 8, 12 バイト (16 以外)
        let invalid_slen = noprop::sample_u8_in(ctx, 0u8..4);

        let mut data = vec![
            0x12, // バージョン 1、パケットタイプ 2
            0x20, 0x29, // 署名
            0x02, // KK フィールド (Even)
        ];
        data.extend_from_slice(&[0u8; 4]); // KEKI (4 バイト)
        data.extend_from_slice(&[2, 0, 2, 0]); // 暗号化方式、認証方式、ストリームカプセル化、resv2
        data.extend_from_slice(&[0, 0, invalid_slen, 4]); // resv3、不正な salt 長/4、鍵長/4

        let result = KmMessage::decode(&data);
        assert!(
            result.is_err(),
            "Salt 長が 16 バイトでない KM メッセージのデコードは失敗する想定"
        );
        Ok(())
    })?;
    Ok(())
}

/// 不正な鍵長を持つ KmMessage のデコードが失敗することを確認する
#[test]
fn prop_km_message_decode_invalid_key_length() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let invalid_klen = noprop::sample_with_rejection(ctx, 64, |ctx| {
            let klen = noprop::sample_u8(ctx);
            // 16, 24, 32 バイトの鍵長に対応する値ではないこと
            (!matches!(klen, 4 | 6 | 8)).then_some(klen)
        });

        let mut data = vec![
            0x12, // バージョン 1、パケットタイプ 2
            0x20, 0x29, // 署名
            0x02, // KK フィールド (Even)
        ];
        data.extend_from_slice(&[0u8; 4]); // KEKI (4 バイト)
        data.extend_from_slice(&[2, 0, 2, 0]); // 暗号化方式、認証方式、ストリームカプセル化、resv2
        data.extend_from_slice(&[0, 0, 4, invalid_klen]); // resv3、salt 長/4=4、不正な鍵長/4
        data.extend_from_slice(&[0u8; 16]); // salt (16 バイト)
        data.extend_from_slice(&[0u8; 24]); // ラップ済み鍵

        let result = KmMessage::decode(&data);
        assert!(
            result.is_err(),
            "klen/4 が 4/6/8 以外の KM メッセージのデコードは失敗する想定"
        );
        Ok(())
    })?;
    Ok(())
}

/// 短すぎる KmMessage のデコードが失敗することを確認する
#[test]
fn prop_km_message_decode_too_short() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let len = noprop::sample_usize_in(ctx, 0..16);
        let data = noprop::sample_bytes_vec(ctx, len);

        let result = KmMessage::decode(&data);
        assert!(
            result.is_err(),
            "16 バイト未満の KM メッセージのデコードは失敗する想定"
        );
        Ok(())
    })?;
    Ok(())
}

/// HandshakeExtension のフィールドが保持されることを確認する
#[test]
fn prop_handshake_extension_struct() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let ext_type = noprop::sample_choice(
            ctx,
            &[
                ExtensionType::HsReq,
                ExtensionType::HsRsp,
                ExtensionType::KmReq,
                ExtensionType::KmRsp,
                ExtensionType::Sid,
                ExtensionType::Congestion,
            ],
        );
        let len = noprop::sample_usize_in(ctx, 0..100);
        let data = noprop::sample_bytes_vec(ctx, len);

        let ext = HandshakeExtension {
            ext_type,
            data: data.clone(),
        };

        assert_eq!(
            ext.ext_type, ext_type,
            "HandshakeExtension の ext_type が保持されない"
        );
        assert_eq!(ext.data, data, "HandshakeExtension の data が保持されない");
        Ok(())
    })?;
    Ok(())
}

/// 未知の型を持つ拡張が無視されることを確認する
#[test]
fn prop_extension_parsing_unknown_type() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let version = noprop::sample_u32(ctx);
        let encryption_field = noprop::sample_u16(ctx);
        let extension_field = noprop::sample_u16(ctx);
        let socket_id = noprop::sample_u32(ctx);
        let unknown_ext_type = sample_invalid_extension_type(ctx);

        // 有効なハンドシェイクパケットを作成し、未知の拡張タイプを追加
        let mut control_info = Vec::new();
        control_info.extend_from_slice(&version.to_be_bytes());
        control_info.extend_from_slice(&encryption_field.to_be_bytes());
        control_info.extend_from_slice(&extension_field.to_be_bytes());
        control_info.extend_from_slice(&0u32.to_be_bytes()); // initial_packet_seq (常に 0)
        control_info.extend_from_slice(&1500u32.to_be_bytes()); // mtu は 1500
        control_info.extend_from_slice(&8192u32.to_be_bytes()); // flow_window は 8192
        control_info.extend_from_slice(&0x00000001u32.to_be_bytes()); // handshake_type は Induction
        control_info.extend_from_slice(&socket_id.to_be_bytes());
        control_info.extend_from_slice(&0u32.to_be_bytes()); // syn_cookie (常に 0)
        control_info.extend_from_slice(&[0u8; 16]); // ピア IP

        // 未知の拡張タイプ
        control_info.extend_from_slice(&unknown_ext_type.to_be_bytes());
        control_info.extend_from_slice(&1u16.to_be_bytes()); // 長さ (4 バイト単位) = 1
        control_info.extend_from_slice(&[0u8; 4]); // 4 バイトの拡張データ

        let packet = ControlPacket {
            control_type: ControlType::Handshake,
            subtype: 0,
            type_specific_info: 0,
            timestamp: 0,
            dest_socket_id: 0,
            control_info,
        };

        // デコードは成功するが、未知の拡張は無視される
        let result = HandshakePacket::decode(&packet);
        assert!(
            result.is_ok(),
            "未知の拡張タイプを含むパケットのデコードは成功する想定"
        );
        let decoded = result.expect("既知の拡張のみを含むパケットのデコードは成功する想定");
        assert!(
            decoded.extensions.is_empty(),
            "未知の拡張タイプが extensions に含まれた"
        );
        Ok(())
    })?;
    Ok(())
}

/// 不正な KK フィールドを持つ KmMessage のデコードが失敗することを確認する
#[test]
fn prop_km_message_decode_invalid_kk_field() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let invalid_kk = noprop::sample_with_rejection(ctx, 64, |ctx| {
            let kk = noprop::sample_u8(ctx);
            (!matches!(kk & 0x03, 0x01 | 0x02)).then_some(kk)
        });

        let mut data = vec![
            0x12, // バージョン 1、パケットタイプ 2
            0x20, 0x29,       // 署名
            invalid_kk, // 不正な KK フィールド
        ];
        data.extend_from_slice(&[0u8; 4]); // KEKI (4 バイト)
        data.extend_from_slice(&[2, 0, 2, 0]); // 暗号化方式、認証方式、ストリームカプセル化、resv2
        data.extend_from_slice(&[0, 0, 4, 4]); // resv3、salt 長/4、鍵長/4
        data.extend_from_slice(&[0u8; 16]); // salt (16 バイト)
        data.extend_from_slice(&[0u8; 24]); // ラップ済み鍵

        let result = KmMessage::decode(&data);
        assert!(
            result.is_err(),
            "不正な KK フィールドを持つ KM メッセージのデコードは失敗する想定"
        );
        Ok(())
    })?;
    Ok(())
}

/// 短いデータでの get_hs_extension が None を返すことを確認する
#[test]
fn prop_get_hs_extension_short_data() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let short_len = noprop::sample_usize_in(ctx, 0..12);

        let mut packet = HandshakePacket::new_conclusion_request(1, 2, 3, 0, false);
        packet.extensions.push(HandshakeExtension {
            ext_type: ExtensionType::HsReq,
            data: vec![0u8; short_len],
        });

        // 12 バイト未満のデータでは None を返す
        let result = packet.get_hs_extension();
        assert!(
            result.is_none(),
            "12 バイト未満の HS 拡張データでは None が返る想定"
        );
        Ok(())
    })?;
    Ok(())
}

/// 拡張を持たないパケットの各取得メソッドの振る舞いを確認する
#[test]
fn prop_no_extensions() -> TestResult {
    let seed = noprop::seed_from_env_or_time("SRT_RS_PBT_SEED")?;
    noprop::Runner::new(seed).run(100, |ctx| {
        let socket_id = noprop::sample_u32(ctx);
        let packet = HandshakePacket::new_induction_request(socket_id);

        assert!(
            packet.get_hs_extension().is_none(),
            "拡張を持たないパケットで HS 拡張が取得された"
        );
        assert!(
            packet.get_km_request().is_none(),
            "拡張を持たないパケットで KM リクエストが取得された"
        );
        assert!(
            packet.get_km_response().is_ok(),
            "拡張を持たないパケットで KM レスポンスの取得が失敗した"
        );
        assert!(
            packet
                .get_km_response()
                .expect("KM レスポンスの取得は成功する想定")
                .is_none(),
            "拡張を持たないパケットで KM レスポンスが取得された"
        );
        assert!(
            packet.get_sid_extension().is_none(),
            "拡張を持たないパケットで SID 拡張が取得された"
        );
        assert!(
            packet.get_congestion_extension().is_none(),
            "拡張を持たないパケットで Congestion 拡張が取得された"
        );
        Ok(())
    })?;
    Ok(())
}
