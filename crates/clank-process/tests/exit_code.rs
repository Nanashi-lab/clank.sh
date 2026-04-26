use brush_core::ExecutionExitCode;
use clank_process::ExitCode;

#[test]
fn from_brush_exit_code_known_values() {
    assert_eq!(
        ExitCode::from(ExecutionExitCode::from(0u8)),
        ExitCode::Success
    );
    assert_eq!(
        ExitCode::from(ExecutionExitCode::from(1u8)),
        ExitCode::Error
    );
    assert_eq!(
        ExitCode::from(ExecutionExitCode::from(2u8)),
        ExitCode::BadArgs
    );
    assert_eq!(
        ExitCode::from(ExecutionExitCode::from(126u8)),
        ExitCode::NotExec
    );
    assert_eq!(
        ExitCode::from(ExecutionExitCode::from(127u8)),
        ExitCode::NotFound
    );
    assert_eq!(
        ExitCode::from(ExecutionExitCode::from(130u8)),
        ExitCode::Interrupted
    );
}

#[test]
fn from_brush_exit_code_unknown_maps_to_error() {
    assert_eq!(
        ExitCode::from(ExecutionExitCode::from(42u8)),
        ExitCode::Error
    );
    assert_eq!(
        ExitCode::from(ExecutionExitCode::from(255u8)),
        ExitCode::Error
    );
}

#[test]
fn exit_code_to_u8_all_variants() {
    assert_eq!(u8::from(ExitCode::Success), 0);
    assert_eq!(u8::from(ExitCode::Error), 1);
    assert_eq!(u8::from(ExitCode::BadArgs), 2);
    assert_eq!(u8::from(ExitCode::Timeout), 3);
    assert_eq!(u8::from(ExitCode::RemoteFail), 4);
    assert_eq!(u8::from(ExitCode::AuthDenied), 5);
    assert_eq!(u8::from(ExitCode::BadJson), 6);
    assert_eq!(u8::from(ExitCode::GolemNA), 7);
    assert_eq!(u8::from(ExitCode::NotExec), 126);
    assert_eq!(u8::from(ExitCode::NotFound), 127);
    assert_eq!(u8::from(ExitCode::Interrupted), 130);
}

#[test]
fn round_trip_known_codes() {
    let known = [
        (ExitCode::Success, 0u8),
        (ExitCode::Error, 1),
        (ExitCode::BadArgs, 2),
        (ExitCode::NotExec, 126),
        (ExitCode::NotFound, 127),
        (ExitCode::Interrupted, 130),
    ];

    for (exit_code, expected_u8) in known {
        // ExitCode -> brush ExecutionExitCode -> ExitCode round trip
        let brush: ExecutionExitCode = exit_code.into();
        let back: ExitCode = brush.into();
        assert_eq!(back, exit_code, "Round trip failed for {exit_code:?}");

        // ExitCode -> u8 preserves value
        assert_eq!(u8::from(exit_code), expected_u8);
    }
}

#[test]
fn exit_code_into_brush_preserves_u8() {
    let code = ExitCode::Interrupted;
    let brush: ExecutionExitCode = code.into();
    assert_eq!(u8::from(brush), 130);
}
