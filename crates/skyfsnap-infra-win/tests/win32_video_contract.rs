//! Layer 4 OS Contract Test: encodes a real H.264 FastStart MP4 via Windows Media Foundation
//! (zero FFmpeg) and verifies valid ISO Base Media (`ftyp`) file output.

#![cfg(windows)]

use skyfsnap_infra_win::recorder_mf::{
    encode_synthetic_mp4_for_test, encode_synthetic_mp4_with_audio_for_test,
};

#[test]
fn windows_media_foundation_encodes_valid_h264_mp4() {
    let path = std::env::temp_dir().join(format!("skyfsnap_mf_test_{}.mp4", std::process::id()));
    let _ = std::fs::remove_file(&path);

    let size = match encode_synthetic_mp4_for_test(&path, 320, 240, 30, 15) {
        Ok(size) => size,
        Err(err) if std::env::var_os("CI").is_some() => {
            eprintln!("Skipping MF H.264 contract test on headless CI: {err}");
            return;
        }
        Err(err) => panic!("Media Foundation H.264 encode should succeed: {err}"),
    };
    assert!(size > 1024, "MP4 output unexpectedly small: {size} bytes");

    let bytes = std::fs::read(&path).expect("read mp4");
    assert!(
        bytes.windows(4).any(|w| w == b"ftyp"),
        "missing ISO MP4 'ftyp' header box"
    );

    let _ = std::fs::remove_file(&path);
}

#[test]
fn windows_media_foundation_muxes_h264_and_aac_audio_mp4() {
    let path = std::env::temp_dir().join(format!("skyfsnap_mf_av_test_{}.mp4", std::process::id()));
    let _ = std::fs::remove_file(&path);

    let size = match encode_synthetic_mp4_with_audio_for_test(&path, 320, 240, 30, 20) {
        Ok(size) => size,
        Err(err) if std::env::var_os("CI").is_some() => {
            eprintln!("Skipping MF H.264+AAC contract test on headless CI: {err}");
            return;
        }
        Err(err) => panic!("Media Foundation H.264 + AAC mux should succeed: {err}"),
    };
    assert!(
        size > 2048,
        "AV MP4 output unexpectedly small: {size} bytes"
    );

    let bytes = std::fs::read(&path).expect("read av mp4");
    assert!(
        bytes.windows(4).any(|w| w == b"ftyp"),
        "missing ISO MP4 'ftyp' header box"
    );

    let _ = std::fs::remove_file(&path);
}
