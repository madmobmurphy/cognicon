// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2027 Ultima Nobis
//! TLS 1.3 with the hybrid post-quantum key exchange X25519MLKEM768.
use anyhow::{Context, Result};
use rustls::crypto::{aws_lc_rs, CryptoProvider};
use rustls::pki_types::{pem::PemObject, CertificateDer, PrivateKeyDer};
use rustls::ServerConfig;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub fn read_certs(path: &Path) -> Result<Vec<CertificateDer<'static>>> {
    Ok(CertificateDer::pem_file_iter(path)?.collect::<Result<_, _>>()?)
}

pub fn server_config(cert: &Path, key: &Path, allow_classical: bool) -> Result<ServerConfig> {
    let mut kx_groups = vec![aws_lc_rs::kx_group::X25519MLKEM768];
    if allow_classical {
        kx_groups.push(aws_lc_rs::kx_group::X25519);
    }
    let provider = CryptoProvider { kx_groups, ..aws_lc_rs::default_provider() };
    let mut config = ServerConfig::builder_with_provider(Arc::new(provider))
        .with_protocol_versions(&[&rustls::version::TLS13])?
        .with_no_client_auth()
        .with_single_cert(read_certs(cert)?, PrivateKeyDer::from_pem_file(key)?)
        .context("the certificate and key do not fit together")?;
    config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    Ok(config)
}

/// Creates a certificate on first start and reuses it afterwards.
pub fn self_signed(dir: &Path, names: &[String]) -> Result<(PathBuf, PathBuf)> {
    let (cert, key) = (dir.join("cert.pem"), dir.join("key.pem"));
    if !cert.exists() || !key.exists() {
        let made = rcgen::generate_simple_self_signed(names.to_vec())?;
        crate::write_private(&key, made.signing_key.serialize_pem().as_bytes())?;
        std::fs::write(&cert, made.cert.pem())?;
    }
    Ok((cert, key))
}
