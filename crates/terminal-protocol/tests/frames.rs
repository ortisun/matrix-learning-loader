use terminal_protocol::{
    ClientControl, FrameError, MAX_CONTROL_BYTES, MAX_INPUT_BYTES, MAX_OUTPUT_BYTES, ServerControl,
    decode_client_control, decode_input, decode_output, decode_server_control, encode_output,
};
use uuid::Uuid;

#[test]
fn resize_rejects_out_of_range_dimensions_and_unknown_fields() {
    assert_eq!(
        decode_client_control(br#"{"type":"resize","cols":80,"rows":24}"#),
        Ok(ClientControl::Resize { cols: 80, rows: 24 })
    );
    for invalid in [
        br#"{"type":"resize","cols":19,"rows":24}"#.as_slice(),
        br#"{"type":"resize","cols":80,"rows":81}"#,
    ] {
        assert_eq!(
            decode_client_control(invalid),
            Err(FrameError::InvalidDimensions)
        );
    }
    assert!(
        decode_client_control(br#"{"type":"resize","cols":80,"rows":24,"command":"extra"}"#)
            .is_err()
    );
    assert!(decode_client_control(br#"{"type":"detach","extra":true}"#).is_err());
    assert_eq!(
        decode_client_control(&vec![b' '; MAX_CONTROL_BYTES + 1]),
        Err(FrameError::TooLarge)
    );
}

#[test]
fn authentication_rejects_malformed_tickets_and_redacts_valid_ones() {
    let secret = "ab".repeat(32);
    let frame = format!(r#"{{"type":"authenticate","ticket":"{secret}","resume":null}}"#);
    let decoded = decode_client_control(frame.as_bytes()).unwrap();
    assert!(!format!("{decoded:?}").contains(&secret));
    let ClientControl::Authenticate { ticket, resume } = decoded else {
        panic!("wrong control")
    };
    assert_eq!(ticket.as_str(), secret);
    assert_eq!(resume, None);
    assert!(decode_client_control(br#"{"type":"authenticate","ticket":"short"}"#).is_err());
}

#[test]
fn input_is_bounded_opaque_bytes_in_client_direction() {
    let bytes = [1, 0, b'\n', 0xff];
    assert_eq!(decode_input(&bytes).unwrap(), &[0, b'\n', 0xff]);
    assert_eq!(decode_input(&[1]), Err(FrameError::EmptyPayload));
    assert_eq!(decode_input(&[2, 65]), Err(FrameError::WrongDirection));
    assert_eq!(
        decode_input(&vec![1; MAX_INPUT_BYTES + 2]),
        Err(FrameError::TooLarge)
    );
}

#[test]
fn output_round_trips_a_generation_and_full_width_byte_offset() {
    let generation = Uuid::from_u128(0x112233445566778899aabbccddeeff00);
    let offset = 9_007_199_254_740_993;
    let wire = encode_output(generation, offset, b"ok\r\n").unwrap();
    assert_eq!(wire[0], 2);
    assert_eq!(&wire[1..17], generation.as_bytes());
    let frame = decode_output(&wire).unwrap();
    assert_eq!(frame.generation, generation);
    assert_eq!(frame.offset, offset);
    assert_eq!(frame.bytes, b"ok\r\n");
    assert_eq!(
        encode_output(generation, u64::MAX, b"x"),
        Err(FrameError::OffsetOverflow)
    );
    assert_eq!(
        encode_output(generation, 0, &vec![0; MAX_OUTPUT_BYTES + 1]),
        Err(FrameError::TooLarge)
    );
}

#[test]
fn server_controls_only_accept_known_status_codes() {
    assert_eq!(
        decode_server_control(br#"{"type":"closed","code":"attempt_expired"}"#),
        Ok(ServerControl::Closed {
            code: terminal_protocol::CloseReason::AttemptExpired
        })
    );
    assert!(decode_server_control(br#"{"type":"closed","code":"shell_failed: secret"}"#).is_err());
}
