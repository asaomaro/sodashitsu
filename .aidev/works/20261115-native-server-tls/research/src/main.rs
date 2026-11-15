fn main() {
 use rustls::pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject};
 let _ = CertificateDer::pem_slice_iter(b"").collect::<Result<Vec<_>, _>>().unwrap();
 assert!(PrivateKeyDer::from_pem_slice(b"").is_err());
 let _ = rustls::ServerConfig::builder_with_provider(std::sync::Arc::new(rustls::crypto::ring::default_provider())).with_safe_default_protocol_versions().unwrap().with_no_client_auth();
 rustls::crypto::ring::default_provider().install_default().unwrap();
 let _ = reqwest::Client::builder().no_proxy().tls_certs_only(Vec::<reqwest::Certificate>::new()).build().unwrap();
 println!("native TLS provider/PEM/client builder probe passed");
}
