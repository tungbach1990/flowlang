//! Frame codec WebSocket: encode server frame + decode client frame có mask.
#![cfg(feature = "http")]

use flow_std::ws::{close_frame, decode, encode, Frame, OP_CLOSE, OP_TEXT};

#[test]
fn encodes_unmasked_text_frame() {
    assert_eq!(encode(OP_TEXT, b"hi"), vec![0x81, 0x02, b'h', b'i']);
}

#[test]
fn decodes_masked_client_frame() {
    // "hi" với mask [1,2,3,4]: 'h'^1 = 0x69, 'i'^2 = 0x6B
    let frame = vec![0x81, 0x82, 1, 2, 3, 4, 0x69, 0x6B];
    let (decoded, used) = decode(&frame, 1024).expect("decode");
    assert_eq!(
        decoded,
        Frame {
            fin: true,
            opcode: OP_TEXT,
            payload: b"hi".to_vec()
        }
    );
    assert_eq!(used, frame.len());
}

#[test]
fn rejects_unmasked_client_frame() {
    let frame = vec![0x81, 0x02, b'h', b'i'];
    assert!(decode(&frame, 1024).is_err());
}

#[test]
fn close_frame_has_code() {
    assert_eq!(close_frame(1000), vec![0x88, 0x02, 0x03, 0xE8]);
    let (decoded, _) = decode(&[0x88, 0x82, 1, 1, 1, 1, 0x03 ^ 1, 0xE8 ^ 1], 1024).expect("decode");
    assert_eq!(decoded.opcode, OP_CLOSE);
    assert_eq!(decoded.payload, vec![0x03, 0xE8]);
}
