use super::*;

#[test]
fn converts_pcm16_multichannel_interleaved_to_mono_f32() {
    let mut bytes = Vec::new();
    // 帧 1: L = 16384 (0.5), R = -16384 (-0.5) => mono = 0.0
    bytes.extend_from_slice(&16_384_i16.to_le_bytes());
    bytes.extend_from_slice(&(-16_384_i16).to_le_bytes());
    // 帧 2: L = 32767 (~1.0), R = 16384 (0.5) => mono ≈ 0.75
    bytes.extend_from_slice(&32_767_i16.to_le_bytes());
    bytes.extend_from_slice(&16_384_i16.to_le_bytes());

    let mut out = Vec::new();
    convert_interleaved_to_mono_f32(&bytes, 2, SampleEncoding::Pcm16, &mut out);
    assert_eq!(out.len(), 2);
    assert!(out[0].abs() < 1e-4);
    assert!((out[1] - 0.75).abs() < 1e-3);
}

#[test]
fn converts_float32_multichannel_interleaved_and_sanitizes_nan() {
    let mut bytes = Vec::new();
    // 帧 1: 4 声道 (0.4, 0.8, 0.0, 0.4) => mono = 0.4
    for v in [0.4_f32, 0.8, 0.0, 0.4] {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    // 帧 2: 含 NaN 与越界值，应安全置零/夹紧
    for v in [f32::NAN, 5.0_f32, -5.0, 0.0] {
        bytes.extend_from_slice(&v.to_le_bytes());
    }

    let mut out = Vec::new();
    convert_interleaved_to_mono_f32(&bytes, 4, SampleEncoding::Float32, &mut out);
    assert_eq!(out.len(), 2);
    assert!((out[0] - 0.4).abs() < 1e-4);
    assert!(out[1].is_finite() && out[1].abs() < 1e-4);
}

#[test]
fn decodes_supported_format_tags() {
    assert_eq!(
        decode_format_tag(WAVE_FORMAT_IEEE_FLOAT, 32, false, false),
        Some(SampleEncoding::Float32)
    );
    assert_eq!(
        decode_format_tag(WAVE_FORMAT_PCM, 16, false, false),
        Some(SampleEncoding::Pcm16)
    );
    assert_eq!(
        decode_format_tag(WAVE_FORMAT_EXTENSIBLE, 32, true, false),
        Some(SampleEncoding::Float32)
    );
    assert_eq!(
        decode_format_tag(WAVE_FORMAT_EXTENSIBLE, 16, false, true),
        Some(SampleEncoding::Pcm16)
    );
    assert_eq!(decode_format_tag(WAVE_FORMAT_PCM, 24, false, false), None);
    assert_eq!(decode_format_tag(0x0055, 16, false, false), None);
}

#[test]
fn retry_backoff_is_bounded_to_three_attempts() {
    let mut backoff = RetryBackoff::new();
    assert_eq!(backoff.next_delay(), Some(Duration::from_millis(250)));
    assert_eq!(backoff.next_delay(), Some(Duration::from_millis(500)));
    assert_eq!(backoff.next_delay(), Some(Duration::from_millis(1000)));
    assert_eq!(backoff.next_delay(), None);
    assert_eq!(backoff.attempts(), 3);

    backoff.reset();
    assert_eq!(backoff.attempts(), 0);
    assert_eq!(backoff.next_delay(), Some(Duration::from_millis(250)));
}

#[test]
fn open_failure_backoff_retries_only_when_reconnecting_and_resets_on_recovery() {
    let mut backoff = RetryBackoff::new();
    // 首次启动即失败（reconnecting = false）应立即降级，不消耗重试次数
    assert_eq!(decide_open_failure_delay(false, &mut backoff), None);
    assert_eq!(backoff.attempts(), 0);

    // 运行态设备失效后进入 reconnecting = true：依次退避 250 / 500 / 1000 ms，第 4 次耗尽
    assert_eq!(
        decide_open_failure_delay(true, &mut backoff),
        Some(Duration::from_millis(250))
    );
    assert_eq!(
        decide_open_failure_delay(true, &mut backoff),
        Some(Duration::from_millis(500))
    );
    assert_eq!(
        decide_open_failure_delay(true, &mut backoff),
        Some(Duration::from_millis(1000))
    );
    assert_eq!(decide_open_failure_delay(true, &mut backoff), None);
    assert_eq!(backoff.attempts(), 3);

    // 重连成功后 reset() 应恢复满额 3 次重试
    backoff.reset();
    assert_eq!(backoff.attempts(), 0);
    assert_eq!(
        decide_open_failure_delay(true, &mut backoff),
        Some(Duration::from_millis(250))
    );
    assert_eq!(backoff.attempts(), 1);
}
