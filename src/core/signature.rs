//! 站点接口签名：`sign = MD5(SHA1(...))`，`nsssjss = Base64(RSA PKCS#1 v1.5 加密)`。

use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use md5::Md5;
use rand_core::OsRng;
use rsa::pkcs1v15::Pkcs1v15Encrypt;
use rsa::pkcs8::DecodePublicKey;
use rsa::RsaPublicKey;
use sha1::{Digest, Sha1};

use crate::core::constants::RSA_PUBLIC_KEY_PEM;
use crate::error::AppError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedHeaders {
    pub time: String,
    pub url: String,
    pub sign: String,
    pub nsssjss: String,
}

fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn public_key() -> Result<&'static RsaPublicKey, AppError> {
    static KEY: OnceLock<Result<RsaPublicKey, String>> = OnceLock::new();
    let key = KEY.get_or_init(|| {
        RsaPublicKey::from_public_key_pem(RSA_PUBLIC_KEY_PEM).map_err(|e| e.to_string())
    });
    match key {
        Ok(k) => Ok(k),
        Err(e) => Err(AppError::Crypto(format!("站点公钥解析失败：{e}"))),
    }
}

/// 纯计算部分，便于用固定时间戳做回归测试。
pub fn sign_request_at(path: &str, ts_ms: i64) -> Result<SignedHeaders, AppError> {
    let payload = format!("{ts_ms}_{path}_bosssoft_platform_095285");
    let sha1 = Sha1::digest(payload.as_bytes());
    let sha1_hex = hex_lower(&sha1);
    let md5 = Md5::digest(sha1_hex.as_bytes());
    let sign = hex_lower(&md5);

    let plain = format!("{path}$${ts_ms}");
    let mut rng = OsRng;
    let encrypted = public_key()?
        .encrypt(&mut rng, Pkcs1v15Encrypt, plain.as_bytes())
        .map_err(|e| AppError::Crypto(format!("RSA 加密失败：{e}")))?;
    let nsssjss = base64::engine::general_purpose::STANDARD.encode(encrypted);

    Ok(SignedHeaders {
        time: ts_ms.to_string(),
        url: path.to_string(),
        sign,
        nsssjss,
    })
}

/// 按原前端逻辑生成签名请求头。
pub fn sign_request(path: &str) -> Result<SignedHeaders, AppError> {
    sign_request_at(path, now_ms())
}
