use std::sync::Arc;

use base64::{
    Engine as _,
    engine::general_purpose::{STANDARD_NO_PAD, URL_SAFE_NO_PAD},
};
use ring::{
    aead, agreement, hkdf,
    rand::{SecureRandom, SystemRandom},
    signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair},
};
use serde_json::json;
use url::Url;

use super::PushError;

pub(super) fn encode(bytes: impl AsRef<[u8]>) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

pub(super) fn decode(value: &str) -> Option<Vec<u8>> {
    let normalized: String = value
        .chars()
        .filter(|c| !c.is_ascii_whitespace())
        .map(|c| match c {
            '-' => '+',
            '_' => '/',
            other => other,
        })
        .collect();
    if normalized.len() - normalized.trim_end_matches('=').len() > 2 {
        return None;
    }
    STANDARD_NO_PAD
        .decode(normalized.trim_end_matches('='))
        .ok()
}

/// The application's VAPID key pair and contact subject, which sign each push (RFC 8292).
#[derive(Clone)]
pub struct Vapid {
    key: Arc<EcdsaKeyPair>,
    public_key: String,
    subject: String,
}

impl std::fmt::Debug for Vapid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Vapid")
            .field("key", &crate::Redacted)
            .field("public_key", &self.public_key)
            .field("subject", &self.subject)
            .finish()
    }
}

impl Vapid {
    /// Load a base64url public key and private scalar with a `mailto:` or `https://` subject.
    /// Invalid or mismatched keys and other subjects return [`PushError::Configuration`].
    pub fn new(public_key: &str, private_key: &str, subject: &str) -> Result<Self, PushError> {
        if !(subject.starts_with("mailto:") || subject.starts_with("https://")) {
            return Err(PushError::Configuration(
                "VAPID subject must use mailto: or https://",
            ));
        }
        let invalid = || PushError::Configuration("Invalid or mismatched VAPID keys");
        let public = decode(public_key).ok_or_else(invalid)?;
        let private = decode(private_key).ok_or_else(invalid)?;
        let key = EcdsaKeyPair::from_private_key_and_public_key(
            &ECDSA_P256_SHA256_FIXED_SIGNING,
            &private,
            &public,
            &SystemRandom::new(),
        )
        .map_err(|_| invalid())?;
        Ok(Self {
            key: Arc::new(key),
            public_key: encode(public),
            subject: subject.into(),
        })
    }

    /// Generates unpadded base64url (public point, private scalar) keys.
    pub fn generate_keys() -> Result<(String, String), PushError> {
        let rng = SystemRandom::new();
        let document = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &rng)
            .map_err(|_| PushError::Crypto)?;
        let key =
            EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, document.as_ref(), &rng)
                .map_err(|_| PushError::Crypto)?;
        // RFC 5208's PrivateKeyInfo contains the RFC 5915 ECPrivateKey.
        // ring generates and validates this DER; extract just the scalar browsers' VAPID tooling exports.
        let mut der = document.as_ref();
        let mut pkcs8 = der_field(&mut der, 0x30)?;
        der_field(&mut pkcs8, 0x02)?;
        der_field(&mut pkcs8, 0x30)?;
        let mut wrapped = der_field(&mut pkcs8, 0x04)?;
        let mut ec = der_field(&mut wrapped, 0x30)?;
        der_field(&mut ec, 0x02)?;
        let private = der_field(&mut ec, 0x04)?;
        if private.len() != 32 {
            return Err(PushError::Crypto);
        }
        Ok((encode(key.public_key().as_ref()), encode(private)))
    }

    /// Return the public key as unpadded base64url.
    pub fn public_key(&self) -> &str {
        &self.public_key
    }

    /// Return the `mailto:` or `https://` contact that push services may reach.
    pub fn subject(&self) -> &str {
        &self.subject
    }

    /// Return the `Authorization` header of a push to this endpoint, with a token that expires
    /// at `expires_at`, in seconds since the Unix epoch. An endpoint without HTTPS or a host
    /// returns [`PushError::Validation`].
    pub fn authorization(&self, endpoint: &Url, expires_at: i64) -> Result<String, PushError> {
        if endpoint.scheme() != "https" || endpoint.host_str().is_none() {
            return Err(PushError::Validation(
                "endpoint",
                "A push endpoint must use HTTPS",
            ));
        }
        let header = encode(br#"{"typ":"JWT","alg":"ES256"}"#);
        let claims = encode(json!({"aud":endpoint.origin().ascii_serialization(), "exp":expires_at, "sub":self.subject}).to_string());
        let signed = format!("{header}.{claims}");
        let signature = self
            .key
            .sign(&SystemRandom::new(), signed.as_bytes())
            .map_err(|_| PushError::Crypto)?;
        Ok(format!(
            "vapid t={signed}.{}, k={}",
            encode(signature.as_ref()),
            self.public_key
        ))
    }
}

// A generated P-256 PrivateKeyInfo fits in 255 bytes, so it only needs
// the short and one-octet long DER length forms.
fn der_field<'a>(input: &mut &'a [u8], tag: u8) -> Result<&'a [u8], PushError> {
    let (&found, rest) = input.split_first().ok_or(PushError::Crypto)?;
    if found != tag {
        return Err(PushError::Crypto);
    }
    let (&len, rest) = rest.split_first().ok_or(PushError::Crypto)?;
    let (len, rest) = match len {
        0..=127 => (len, rest),
        0x81 => rest
            .split_first()
            .map(|(len, rest)| (*len, rest))
            .ok_or(PushError::Crypto)?,
        _ => return Err(PushError::Crypto),
    };
    let (value, next) = rest
        .split_at_checked(len as usize)
        .ok_or(PushError::Crypto)?;
    *input = next;
    Ok(value)
}

fn private_key() -> Result<agreement::EphemeralPrivateKey, PushError> {
    agreement::EphemeralPrivateKey::generate(&agreement::ECDH_P256, &SystemRandom::new())
        .map_err(|_| PushError::Crypto)
}

pub(super) fn validate_public_key(public: &[u8]) -> Result<(), PushError> {
    let invalid = || {
        PushError::Validation(
            "keys.p256dh",
            "A valid uncompressed P-256 public key is required",
        )
    };
    if public.len() != 65 || public[0] != 4 {
        return Err(invalid());
    }
    let peer = agreement::UnparsedPublicKey::new(&agreement::ECDH_P256, public);
    agreement::agree_ephemeral(private_key()?, &peer, |_| ()).map_err(|_| invalid())
}

struct OutputLength(usize);
impl hkdf::KeyType for OutputLength {
    fn len(&self) -> usize {
        self.0
    }
}

fn expand<const N: usize>(prk: &hkdf::Prk, info: &[&[u8]]) -> Result<[u8; N], PushError> {
    let mut output = [0u8; N];
    prk.expand(info, OutputLength(N))
        .and_then(|key| key.fill(&mut output))
        .map_err(|_| PushError::Crypto)?;
    Ok(output)
}

fn record_keys(
    shared: &[u8],
    browser: &[u8],
    server: &[u8],
    auth: &[u8],
    salt: &[u8],
) -> Result<([u8; 16], [u8; 12]), PushError> {
    let prk = hkdf::Salt::new(hkdf::HKDF_SHA256, auth).extract(shared);
    let input = expand::<32>(&prk, &[b"WebPush: info\0", browser, server])?;
    let prk = hkdf::Salt::new(hkdf::HKDF_SHA256, salt).extract(&input);
    Ok((
        expand(&prk, &[b"Content-Encoding: aes128gcm\0"])?,
        expand(&prk, &[b"Content-Encoding: nonce\0"])?,
    ))
}

/// The longest payload, in bytes, that fits in the single 4096-byte record every push service accepts.
pub const MAX_PAYLOAD_BYTES: usize = 3993;

/// Encrypts a single RFC 8291 record with a fresh ECDH key and salt.
pub fn encrypt(payload: &[u8], browser: &[u8], auth: &[u8]) -> Result<Vec<u8>, PushError> {
    if payload.len() > MAX_PAYLOAD_BYTES {
        return Err(PushError::PayloadTooLarge);
    }
    if auth.len() != 16 {
        return Err(PushError::Validation(
            "keys.auth",
            "A 16-byte authentication secret is required",
        ));
    }
    let sender = private_key()?;
    let server = sender.compute_public_key().map_err(|_| PushError::Crypto)?;
    let mut salt = [0u8; 16];
    SystemRandom::new()
        .fill(&mut salt)
        .map_err(|_| PushError::Crypto)?;
    let peer = agreement::UnparsedPublicKey::new(&agreement::ECDH_P256, browser);
    let (key, nonce) = agreement::agree_ephemeral(sender, &peer, |shared| {
        record_keys(shared, browser, server.as_ref(), auth, &salt)
    })
    .map_err(|_| PushError::Validation("keys.p256dh", "Invalid P-256 public key"))??;
    let key = aead::UnboundKey::new(&aead::AES_128_GCM, &key).map_err(|_| PushError::Crypto)?;
    let mut record = payload.to_vec();
    record.push(2);
    aead::LessSafeKey::new(key)
        .seal_in_place_append_tag(
            aead::Nonce::assume_unique_for_key(nonce),
            aead::Aad::empty(),
            &mut record,
        )
        .map_err(|_| PushError::Crypto)?;
    let mut body = Vec::with_capacity(86 + record.len());
    body.extend_from_slice(&salt);
    body.extend_from_slice(&4096u32.to_be_bytes());
    body.push(65);
    body.extend_from_slice(server.as_ref());
    body.extend_from_slice(&record);
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey};
    use serde_json::Value;

    #[test]
    fn signs_es256_using_the_php_compatible_raw_key_format() {
        let (public, private) = Vapid::generate_keys().unwrap();
        assert_eq!(decode(&private).unwrap().len(), 32);
        let vapid = Vapid::new(&public, &private, "mailto:push@acme.test").unwrap();
        let endpoint = Url::parse("https://updates.push.services.mozilla.com:8443/path").unwrap();
        let auth = vapid.authorization(&endpoint, 1234).unwrap();
        let (token, k) = auth
            .strip_prefix("vapid t=")
            .unwrap()
            .split_once(", k=")
            .unwrap();
        assert_eq!(k, public);
        let (signed, signature) = token.rsplit_once('.').unwrap();
        let (_, claims) = signed.split_once('.').unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&decode(claims).unwrap()).unwrap(),
            json!({"aud":"https://updates.push.services.mozilla.com:8443","sub":"mailto:push@acme.test","exp":1234})
        );
        UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, decode(&public).unwrap())
            .verify(signed.as_bytes(), &decode(signature).unwrap())
            .unwrap();
        let (_, unrelated) = Vapid::generate_keys().unwrap();
        assert!(Vapid::new(&public, &unrelated, "https://acme.test").is_err());
    }

    #[test]
    fn derives_the_keys_that_open_the_rfc_8291_example() {
        let browser=decode("BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4").unwrap();
        let shared = decode("kyrL1jIIOHEzg3sM2ZWRHDRB62YACZhhSlknJ672kSs").unwrap();
        let mut message=decode(concat!("DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_",
            "yl95bQpu6cVPTpK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN")).unwrap();
        let auth = decode("BTBZMqHH6r4Tts7J_aSIgg").unwrap();
        let (key, nonce) =
            record_keys(&shared, &browser, &message[21..86], &auth, &message[..16]).unwrap();
        let key = aead::LessSafeKey::new(aead::UnboundKey::new(&aead::AES_128_GCM, &key).unwrap());
        assert_eq!(
            key.open_in_place(
                aead::Nonce::assume_unique_for_key(nonce),
                aead::Aad::empty(),
                &mut message[86..]
            )
            .unwrap(),
            b"When I grow up, I want to be a watermelon\x02"
        );
    }

    #[test]
    fn browser_decrypts_a_freshly_generated_message() {
        let browser = private_key().unwrap();
        let public = browser.compute_public_key().unwrap();
        let auth = [42; 16];
        let mut body = encrypt(b"hello", public.as_ref(), &auth).unwrap();
        let other = encrypt(b"hello", public.as_ref(), &auth).unwrap();
        assert_ne!(&body[..16], &other[..16]);
        assert_ne!(&body[21..86], &other[21..86]);
        assert_eq!(&body[16..21], &[0, 0, 16, 0, 65]);
        let peer = agreement::UnparsedPublicKey::new(&agreement::ECDH_P256, &body[21..86]);
        let (key, nonce) = agreement::agree_ephemeral(browser, &peer, |shared| {
            record_keys(shared, public.as_ref(), &body[21..86], &auth, &body[..16])
        })
        .unwrap()
        .unwrap();
        let key = aead::LessSafeKey::new(aead::UnboundKey::new(&aead::AES_128_GCM, &key).unwrap());
        assert_eq!(
            key.open_in_place(
                aead::Nonce::assume_unique_for_key(nonce),
                aead::Aad::empty(),
                &mut body[86..]
            )
            .unwrap(),
            b"hello\x02"
        );
    }
}
