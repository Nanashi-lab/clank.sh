use clank_grease::trust::{
    CapabilityApprovalResult, PackageArtifact, SignatureMaterial, SignatureVerifier,
    TransparencyProof, TransparencyVerifier, TrustError, validate_capability_approval,
    validate_trust,
};

struct MockSignatureVerifier {
    valid: bool,
}

impl SignatureVerifier for MockSignatureVerifier {
    fn verify(&self, _metadata: &[u8], _signature: &[u8]) -> bool {
        self.valid
    }
}

struct MockTransparencyVerifier {
    valid: bool,
}

impl TransparencyVerifier for MockTransparencyVerifier {
    fn verify(&self, _proof: &TransparencyProof<'_>) -> bool {
        self.valid
    }
}

fn artifact<'a>(
    payload: &'a [u8],
    expected_digest_hex: &'a str,
    transparency: Option<TransparencyProof<'a>>,
) -> PackageArtifact<'a> {
    PackageArtifact {
        payload,
        expected_digest_hex,
        signature: SignatureMaterial {
            metadata: b"metadata",
            signature_bytes: b"signature",
        },
        transparency,
    }
}

#[test]
fn digest_mismatch_fails_install_eligibility() {
    let package = artifact(
        b"hello world",
        "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff",
        Some(TransparencyProof {
            log_id: "rekor",
            entry: b"entry",
        }),
    );

    let err = validate_trust(
        &package,
        &MockSignatureVerifier { valid: true },
        &MockTransparencyVerifier { valid: true },
    )
    .expect_err("digest mismatch should fail closed");

    assert!(matches!(err, TrustError::DigestMismatch { .. }));
}

#[test]
fn signature_failure_blocks_install() {
    let package = artifact(
        b"hello world",
        "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9",
        Some(TransparencyProof {
            log_id: "rekor",
            entry: b"entry",
        }),
    );

    let err = validate_trust(
        &package,
        &MockSignatureVerifier { valid: false },
        &MockTransparencyVerifier { valid: true },
    )
    .expect_err("signature failure must block install");

    assert_eq!(err, TrustError::SignatureInvalid);
}

#[test]
fn missing_transparency_proof_blocks_install() {
    let package = artifact(
        b"hello world",
        "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9",
        None,
    );

    let err = validate_trust(
        &package,
        &MockSignatureVerifier { valid: true },
        &MockTransparencyVerifier { valid: true },
    )
    .expect_err("missing transparency proof must block install");

    assert_eq!(err, TrustError::TransparencyProofMissing);
}

#[test]
fn non_interactive_without_explicit_approval_is_rejected() {
    let result = validate_capability_approval(false, None);
    assert_eq!(
        result,
        Err(TrustError::NonInteractiveCapabilityApprovalRequired)
    );
}

#[test]
fn interactive_without_approval_returns_pending_machine_state() {
    let result = validate_capability_approval(true, None).expect("pending approval state");
    assert_eq!(result, CapabilityApprovalResult::Pending);
}

#[test]
fn interactive_explicit_denial_returns_denied_machine_state() {
    let result = validate_capability_approval(true, Some(false)).expect("denied approval state");
    assert_eq!(result, CapabilityApprovalResult::Denied);
}
