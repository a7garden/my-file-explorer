//! 암호화한 접속. 인증서는 Windows가 믿는 것이면 믿고, 아니면 사용자가 확인한 것만 믿는다.
//! NAS와 사내 서버는 스스로 만든 인증서를 많이 쓴다.

use crate::{
    error::{AppError, Result},
    model::Question,
};
use parking_lot::Mutex;
use rustls::{
    client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
    crypto::{ring, CryptoProvider},
    pki_types::{CertificateDer, ServerName, UnixTime},
    ClientConfig, DigitallySignedStruct, SignatureScheme,
};
use sha2::{Digest, Sha256};
use std::{fmt::Write, sync::Arc};

/// 인증서의 지문. 브라우저가 보여 주는 것과 같은 모양이다.
fn fingerprint(certificate: &CertificateDer) -> String {
    let mut text = String::new();
    for (index, byte) in Sha256::digest(certificate).iter().enumerate() {
        let _ = write!(text, "{}{byte:02X}", if index > 0 { ":" } else { "" });
    }
    text
}

/// 믿을 수 없던 인증서의 지문
#[derive(Debug, Default)]
pub struct Doubt(Mutex<Option<String>>);

impl Doubt {
    /// 믿을지 묻는다. 인증서 때문에 접속하지 못한 것이 아니면 받은 오류를 그대로 돌려준다.
    pub fn settle(&self, trust: Option<&str>, talk: &dyn super::Talk, error: AppError) -> Result<String> {
        let Some(fingerprint) = self.0.lock().take() else { return Err(error) };
        let shown = fingerprint.clone();
        talk.ask(match trust.filter(|trust| *trust != super::PLAIN) {
            None => Question::UnknownCertificate { fingerprint: shown },
            Some(_) => Question::ChangedServer { fingerprint: shown },
        })?;
        Ok(fingerprint)
    }
}

#[derive(Debug)]
struct Checker {
    usual: rustls_platform_verifier::Verifier,
    trusted: Option<String>,
    doubt: Arc<Doubt>,
}

impl ServerCertVerifier for Checker {
    fn verify_server_cert(
        &self,
        certificate: &CertificateDer,
        others: &[CertificateDer],
        name: &ServerName,
        ocsp: &[u8],
        now: UnixTime,
    ) -> std::result::Result<ServerCertVerified, rustls::Error> {
        // 확인한 인증서가 만료되었거나 이름이 달라도, 사용자가 바로 그 서버라고 한 것이다.
        let fingerprint = fingerprint(certificate);
        if self.trusted.as_ref() == Some(&fingerprint) {
            return Ok(ServerCertVerified::assertion());
        }
        self.usual
            .verify_server_cert(certificate, others, name, ocsp, now)
            .inspect_err(|_| *self.doubt.0.lock() = Some(fingerprint))
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer,
        signature: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        self.usual.verify_tls12_signature(message, certificate, signature)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer,
        signature: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        self.usual.verify_tls13_signature(message, certificate, signature)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.usual.supported_verify_schemes()
    }
}

fn odd(error: rustls::Error) -> AppError {
    AppError::other(format!("암호화를 준비하지 못했습니다: {error}"))
}

/// 암호를 다루는 쪽
#[expect(deprecated, reason = "aws-lc는 만들 때 다른 도구가 더 필요하다")]
pub fn provider() -> Arc<CryptoProvider> {
    Arc::new(ring::default_provider())
}

pub fn config(trust: Option<&str>) -> Result<(ClientConfig, Arc<Doubt>)> {
    let provider = provider();
    let doubt = Arc::new(Doubt::default());
    let checker = Checker {
        usual: rustls_platform_verifier::Verifier::new(provider.clone()).map_err(odd)?,
        trusted: trust.map(str::to_string),
        doubt: doubt.clone(),
    };
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(odd)?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(checker))
        .with_no_client_auth();
    Ok((config, doubt))
}
