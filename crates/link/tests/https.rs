//! A server with a certificate from its own network, as companies and reverse proxies such as Caddy issue them.

use mindpalace_link::ai::AiServer;
use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, Issuer, KeyPair, KeyUsagePurpose};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls::{ServerConfig, crypto::ring, pki_types::PrivateKeyDer};

/// The address of the server and the certificate of who vouches for it.
async fn server() -> (String, String) {
    let mut ca = CertificateParams::new(vec![]).unwrap();
    ca.distinguished_name.push(DnType::CommonName, "Zertifikate im Haus");
    ca.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    ca.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::DigitalSignature];
    let ca_key = KeyPair::generate().unwrap();
    let pem = ca.self_signed(&ca_key).unwrap().pem();
    let key = KeyPair::generate().unwrap();
    let mut own = CertificateParams::new(vec!["localhost".to_string()]).unwrap();
    own.distinguished_name.push(DnType::CommonName, "localhost");
    own.extended_key_usages = vec![rcgen::ExtendedKeyUsagePurpose::ServerAuth];
    let cert = own.signed_by(&key, &Issuer::new(ca, ca_key)).unwrap();
    #[allow(deprecated)]
    let tls = ServerConfig::builder_with_provider(Arc::new(ring::default_provider()))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![cert.der().clone()], PrivateKeyDer::Pkcs8(key.serialize_der().into()))
        .unwrap();
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("https://localhost:{}/v1", l.local_addr().unwrap().port());
    let tls = TlsAcceptor::from(Arc::new(tls));
    tokio::spawn(async move {
        while let Ok((s, _)) = l.accept().await {
            let tls = tls.clone();
            tokio::spawn(async move {
                let Ok(mut s) = tls.accept(s).await else { return };
                let _request = s.read(&mut [0; 4096]).await;
                let body = r#"{"data":[{"id":"klein"}]}"#;
                s.write_all(format!("HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len()).as_bytes()).await.ok();
                s.shutdown().await.ok();
            });
        }
    });
    (base, pem)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_certificate_from_ones_own_network() {
    let (base, pem) = server().await;
    let models = async |ca: &str| AiServer { base_url: base.clone(), ca_cert: ca.into(), ..Default::default() }.models().await;
    models("").await.unwrap_err();
    assert_eq!(models(&pem).await.unwrap(), ["klein"]);
    // a form with a single line swallows the line breaks, others write them as \n
    assert_eq!(models(&pem.replace(['\r', '\n'], "")).await.unwrap(), ["klein"]);
    assert_eq!(models(&pem.replace("\r\n", "\n").replace('\n', "\\n")).await.unwrap(), ["klein"]);
    // that of somebody else does not help, and nonsense is named
    let (_, other) = server().await;
    models(&other).await.unwrap_err();
    assert!(models("abc").await.unwrap_err().contains("BEGIN CERTIFICATE"));
}

#[tokio::test]
async fn nothing_leaves_ones_own_network_unencrypted() {
    for base in ["http://8.8.8.8/v1", "8.8.8.8:8000", "http://[2001:4860:4860::8888]/v1"] {
        let ai = AiServer { base_url: base.into(), ..Default::default() };
        assert!(ai.is_plain());
        assert!(ai.models().await.unwrap_err().contains("https://"), "{base}");
    }
    assert!(!AiServer { base_url: "https://ki.example".into(), ..Default::default() }.is_plain() && !AiServer::default().is_plain());
}
