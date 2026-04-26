#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageArtifact<'a> {
    pub payload: &'a [u8],
    pub expected_digest_hex: &'a str,
    pub signature: SignatureMaterial<'a>,
    pub transparency: Option<TransparencyProof<'a>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignatureMaterial<'a> {
    pub metadata: &'a [u8],
    pub signature_bytes: &'a [u8],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransparencyProof<'a> {
    pub log_id: &'a str,
    pub entry: &'a [u8],
}

pub trait SignatureVerifier {
    fn verify(&self, metadata: &[u8], signature: &[u8]) -> bool;
}

pub trait TransparencyVerifier {
    fn verify(&self, proof: &TransparencyProof<'_>) -> bool;
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum TrustError {
    #[error("package digest mismatch")]
    DigestMismatch { expected: String, actual: String },

    #[error("package signature verification failed")]
    SignatureInvalid,

    #[error("transparency proof is missing")]
    TransparencyProofMissing,

    #[error("transparency proof verification failed")]
    TransparencyProofInvalid,

    #[error("non-interactive install requires explicit capability approval")]
    NonInteractiveCapabilityApprovalRequired,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapabilityApprovalResult {
    Approved,
    Pending,
    Denied,
}

pub fn validate_trust<S, T>(
    artifact: &PackageArtifact<'_>,
    signature_verifier: &S,
    transparency_verifier: &T,
) -> Result<(), TrustError>
where
    S: SignatureVerifier,
    T: TransparencyVerifier,
{
    let actual = format!("{:x}", Sha256::digest(artifact.payload));
    if actual != artifact.expected_digest_hex.to_ascii_lowercase() {
        return Err(TrustError::DigestMismatch {
            expected: artifact.expected_digest_hex.to_string(),
            actual,
        });
    }

    if !signature_verifier.verify(
        artifact.signature.metadata,
        artifact.signature.signature_bytes,
    ) {
        return Err(TrustError::SignatureInvalid);
    }

    let proof = artifact
        .transparency
        .as_ref()
        .ok_or(TrustError::TransparencyProofMissing)?;
    if !transparency_verifier.verify(proof) {
        return Err(TrustError::TransparencyProofInvalid);
    }

    Ok(())
}

pub fn validate_capability_approval(
    interactive: bool,
    explicit_approval: Option<bool>,
) -> Result<CapabilityApprovalResult, TrustError> {
    if interactive {
        return Ok(match explicit_approval {
            Some(true) => CapabilityApprovalResult::Approved,
            Some(false) => CapabilityApprovalResult::Denied,
            None => CapabilityApprovalResult::Pending,
        });
    }

    if explicit_approval != Some(true) {
        return Err(TrustError::NonInteractiveCapabilityApprovalRequired);
    }

    Ok(CapabilityApprovalResult::Approved)
}
use sha2::{Digest, Sha256};
