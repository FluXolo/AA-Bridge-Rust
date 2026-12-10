//! Head-unit TLS identity (`headunit.crt` + `headunit.key`) using `rustls` + `ring`.

use std::io::BufReader;
use std::sync::Arc;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::client::ResolvesClientCert;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls::sign::CertifiedKey;
use rustls::{ClientConfig, DigitallySignedStruct, Error as RustlsError, SignatureScheme};
use sha2::{Digest, Sha256};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum IdentityError {
    #[error("certificate PEM contained no certificates")]
    NoCertificates,
    #[error("headunit.key is PKCS#1; re-encode as PKCS#8 (openssl pkcs8 -topk8 -nocrypt)")]
    Pkcs1Unsupported,
    #[error("private key PEM contained no usable key")]
    NoPrivateKey,
    #[error("failed to parse PEM: {0}")]
    Pem(#[from] std::io::Error),
    #[error("TLS configuration error: {0}")]
    Tls(#[from] RustlsError),
}

/// Permissive server certificate verifier matching `AaIdentity.kt`'s diagnostic TrustManager
/// (Gearhead does not present a trusted CA chain on 127.0.0.1:5277).
#[derive(Debug)]
struct StaticClientCertResolver(Arc<CertifiedKey>);

impl ResolvesClientCert for StaticClientCertResolver {
    fn resolve(
        &self,
        _root_hint_subjects: &[&[u8]],
        _sigschemes: &[SignatureScheme],
    ) -> Option<Arc<CertifiedKey>> {
        Some(Arc::clone(&self.0))
    }

    fn has_certs(&self) -> bool {
        true
    }
}

#[derive(Debug)]
struct AcceptAnyServerCert {
    schemes: Vec<SignatureScheme>,
}

impl AcceptAnyServerCert {
    fn new() -> Self {
        #[allow(deprecated)]
        let schemes = rustls::crypto::ring::default_provider()
            .signature_verification_algorithms
            .supported_schemes();
        Self { schemes }
    }
}

impl ServerCertVerifier for AcceptAnyServerCert {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, RustlsError> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, RustlsError> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, RustlsError> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.schemes.clone()
    }
}

pub struct AaIdentity {
    pub chain: Vec<CertificateDer<'static>>,
    key: PrivateKeyDer<'static>,
    pub source: String,
    client_config_full: Arc<ClientConfig>,
    client_config_leaf: Arc<ClientConfig>,
}

impl Clone for AaIdentity {
    fn clone(&self) -> Self {
        Self {
            chain: self.chain.clone(),
            key: self.key.clone_key(),
            source: self.source.clone(),
            client_config_full: Arc::clone(&self.client_config_full),
            client_config_leaf: Arc::clone(&self.client_config_leaf),
        }
    }
}

impl AaIdentity {
    pub fn from_pem(
        cert_pem: &[u8],
        key_pem: &[u8],
        source: impl Into<String>,
    ) -> Result<Self, IdentityError> {
        let key_text = String::from_utf8_lossy(key_pem);
        if key_text.contains("BEGIN RSA PRIVATE KEY") {
            return Err(IdentityError::Pkcs1Unsupported);
        }

        let mut cert_reader = BufReader::new(cert_pem);
        let chain: Vec<CertificateDer<'static>> =
            rustls_pemfile::certs(&mut cert_reader).collect::<Result<Vec<_>, _>>()?;
        if chain.is_empty() {
            return Err(IdentityError::NoCertificates);
        }

        let mut key_reader = BufReader::new(key_pem);
        let key =
            rustls_pemfile::private_key(&mut key_reader)?.ok_or(IdentityError::NoPrivateKey)?;

        let leaf_chain = vec![chain[0].clone()];
        let client_config_full = Self::build_client_config(chain.clone(), key.clone_key())?;
        let client_config_leaf = Self::build_client_config(leaf_chain, key.clone_key())?;

        Ok(Self {
            chain,
            key,
            source: source.into(),
            client_config_full,
            client_config_leaf,
        })
    }

    fn build_client_config(
        present_chain: Vec<CertificateDer<'static>>,
        key: PrivateKeyDer<'static>,
    ) -> Result<Arc<ClientConfig>, RustlsError> {
        #[allow(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let signing_key = provider.key_provider.load_private_key(key)?;
        let certified_key = Arc::new(CertifiedKey::new(present_chain, signing_key));
        let cfg = ClientConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS12])?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(AcceptAnyServerCert::new()))
            .with_client_cert_resolver(Arc::new(StaticClientCertResolver(certified_key)));
        Ok(Arc::new(cfg))
    }

    pub fn client_config_leaf_only(&self) -> Arc<ClientConfig> {
        Arc::clone(&self.client_config_leaf)
    }

    pub fn client_config_full_chain(&self) -> Arc<ClientConfig> {
        Arc::clone(&self.client_config_full)
    }

    pub fn leaf_fingerprint_sha256(&self) -> String {
        cert_fingerprint_sha256(&self.chain[0])
    }

    pub fn clone_key(&self) -> PrivateKeyDer<'static> {
        self.key.clone_key()
    }

    pub fn describe(&self) -> String {
        format!(
            "identity from {}: sha256={} chain={}",
            self.source,
            self.leaf_fingerprint_sha256(),
            self.chain.len()
        )
    }
}

pub fn cert_fingerprint_sha256(cert: &CertificateDer<'_>) -> String {
    let digest = Sha256::digest(cert.as_ref());
    digest
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(":")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_repo_headunit_cert_and_key_with_expected_fingerprint() {
        let cert_pem = include_bytes!("../../../../app/src/main/assets/aa/headunit.crt");
        let key_pem = include_bytes!("../../../../app/src/main/assets/aa/headunit.key");
        let id = AaIdentity::from_pem(cert_pem, key_pem, "assets/aa/headunit.crt").unwrap();
        assert_eq!(2, id.chain.len());
        assert_eq!(
            "1C:0E:0E:F9:E6:72:DD:1A:63:AB:4D:61:AF:AA:89:96:A5:7C:A7:AA:96:6D:19:22:B9:7D:8F:93:85:EA:3C:35",
            id.leaf_fingerprint_sha256()
        );
    }

    #[test]
    fn rejects_pkcs1_private_key() {
        let cert_pem = include_bytes!("../../../../app/src/main/assets/aa/headunit.crt");
        let pkcs1 = b"-----BEGIN RSA PRIVATE KEY-----\nAAAA\n-----END RSA PRIVATE KEY-----\n";
        let err = AaIdentity::from_pem(cert_pem, pkcs1, "test").err().unwrap();
        assert!(matches!(err, IdentityError::Pkcs1Unsupported));
    }
}
