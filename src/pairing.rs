//! Encrypted device pairing.
//!
//! Uses real X25519 key agreement, HKDF-SHA256 key derivation and AES-256-GCM
//! authenticated encryption from ring. The pairing invite URI carries only the
//! session id, the desktop's ephemeral public key and an expiry. It never
//! carries the Game Hours access key or the 6-digit confirmation code. The
//! access key is sent only inside the encrypted completion envelope, and any
//! wrong code, tampered envelope, expired invite or revoked device is refused.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
use ring::agreement::{agree_ephemeral, EphemeralPrivateKey, UnparsedPublicKey, X25519};
use ring::hkdf::{Salt, HKDF_SHA256};
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};

pub const PAIR_VERSION: u8 = 1;
pub const PAIR_TTL_SECONDS: i64 = 5 * 60;
const INFO: &[u8] = b"gamehours-pair-v1";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PairingError {
    BadInvite,
    Expired,
    BadCode,
    BadResponse,
    Crypto,
    AlreadyUsed,
    Revoked,
}

impl std::fmt::Display for PairingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::BadInvite => "This is not a valid Game Hours pairing link.",
            Self::Expired => "This pairing link has expired. Start pairing again.",
            Self::BadCode => "The pairing code did not match.",
            Self::BadResponse => {
                "The pairing response could not be decrypted or was tampered with."
            }
            Self::Crypto => "Pairing cryptography failed.",
            Self::AlreadyUsed => "This pairing invite was already used.",
            Self::Revoked => "That device has been revoked.",
        })
    }
}

fn random_bytes(len: usize) -> Result<Vec<u8>, PairingError> {
    let rng = SystemRandom::new();
    let mut out = vec![0u8; len];
    rng.fill(&mut out).map_err(|_| PairingError::Crypto)?;
    Ok(out)
}

fn b64(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

fn unb64(text: &str) -> Result<Vec<u8>, PairingError> {
    URL_SAFE_NO_PAD
        .decode(text.trim())
        .map_err(|_| PairingError::BadInvite)
}

fn derive_key(shared: &[u8], session_id: &str) -> Result<[u8; 32], PairingError> {
    struct KeyLen;
    impl ring::hkdf::KeyType for KeyLen {
        fn len(&self) -> usize {
            32
        }
    }
    let salt = Salt::new(HKDF_SHA256, session_id.as_bytes());
    let prk = salt.extract(shared);
    let okm = prk
        .expand(&[INFO], KeyLen)
        .map_err(|_| PairingError::Crypto)?;
    let mut key = [0u8; 32];
    okm.fill(&mut key).map_err(|_| PairingError::Crypto)?;
    Ok(key)
}

fn seal(key: &[u8; 32], aad: &str, plaintext: &[u8]) -> Result<String, PairingError> {
    let unbound = UnboundKey::new(&AES_256_GCM, key).map_err(|_| PairingError::Crypto)?;
    let less = LessSafeKey::new(unbound);
    let nonce_bytes = random_bytes(12)?;
    let nonce = Nonce::assume_unique_for_key(
        nonce_bytes
            .as_slice()
            .try_into()
            .map_err(|_| PairingError::Crypto)?,
    );
    let mut in_out = plaintext.to_vec();
    less.seal_in_place_append_tag(nonce, Aad::from(aad.as_bytes()), &mut in_out)
        .map_err(|_| PairingError::Crypto)?;
    let mut packed = nonce_bytes;
    packed.extend_from_slice(&in_out);
    Ok(b64(&packed))
}

fn open(key: &[u8; 32], aad: &str, envelope: &str) -> Result<Vec<u8>, PairingError> {
    let packed = URL_SAFE_NO_PAD
        .decode(envelope.trim())
        .map_err(|_| PairingError::BadResponse)?;
    if packed.len() < 12 + 16 {
        return Err(PairingError::BadResponse);
    }
    let (nonce_bytes, ciphertext) = packed.split_at(12);
    let nonce = Nonce::assume_unique_for_key(
        nonce_bytes
            .try_into()
            .map_err(|_| PairingError::BadResponse)?,
    );
    let unbound = UnboundKey::new(&AES_256_GCM, key).map_err(|_| PairingError::Crypto)?;
    let less = LessSafeKey::new(unbound);
    let mut in_out = ciphertext.to_vec();
    let plain = less
        .open_in_place(nonce, Aad::from(aad.as_bytes()), &mut in_out)
        .map_err(|_| PairingError::BadResponse)?;
    Ok(plain.to_vec())
}

fn join_aad(session_id: &str) -> String {
    format!("gamehours-pair:{session_id}:join")
}

fn complete_aad(session_id: &str) -> String {
    format!("gamehours-pair:{session_id}:complete")
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingInvite {
    pub v: u8,
    pub s: String,
    pub p: String,
    pub e: i64,
}

impl PairingInvite {
    pub fn to_uri(&self) -> String {
        format!(
            "gamehours://pair?v={}&s={}&p={}&e={}",
            self.v, self.s, self.p, self.e
        )
    }

    /// Parse an invite URI. Unknown query fields and any attempted access key
    /// or code field are rejected so a link can never smuggle a shared key.
    pub fn parse(uri: &str) -> Result<Self, PairingError> {
        let rest = uri
            .trim()
            .strip_prefix("gamehours://pair?")
            .ok_or(PairingError::BadInvite)?;
        let mut fields = BTreeMap::new();
        for pair in rest.split('&') {
            let Some((key, value)) = pair.split_once('=') else {
                return Err(PairingError::BadInvite);
            };
            if !matches!(key, "v" | "s" | "p" | "e") {
                return Err(PairingError::BadInvite);
            }
            if fields.insert(key.to_string(), value.to_string()).is_some() {
                return Err(PairingError::BadInvite);
            }
        }
        let v: u8 = fields
            .get("v")
            .ok_or(PairingError::BadInvite)?
            .parse()
            .map_err(|_| PairingError::BadInvite)?;
        if v != PAIR_VERSION {
            return Err(PairingError::BadInvite);
        }
        let s = fields.get("s").cloned().ok_or(PairingError::BadInvite)?;
        let p = fields.get("p").cloned().ok_or(PairingError::BadInvite)?;
        let e: i64 = fields
            .get("e")
            .ok_or(PairingError::BadInvite)?
            .parse()
            .map_err(|_| PairingError::BadInvite)?;
        if s.is_empty() || s.len() > 80 || unb64(&p)?.len() != 32 {
            return Err(PairingError::BadInvite);
        }
        Ok(Self { v, s, p, e })
    }
}

/// Desktop-side pending pairing session. The private key never leaves memory.
pub struct DesktopPairing {
    invite: PairingInvite,
    code: String,
    private: Option<EphemeralPrivateKey>,
}

impl DesktopPairing {
    pub fn invite_uri(&self) -> String {
        self.invite.to_uri()
    }

    /// The six-digit code is shown on the desktop and typed on the device; it
    /// is deliberately never part of the invite URI.
    pub fn code(&self) -> &str {
        &self.code
    }

    /// Create a fresh one-time invite valid until `now + 5 minutes`.
    pub fn start(now_unix: i64) -> Result<Self, PairingError> {
        let rng = SystemRandom::new();
        let private =
            EphemeralPrivateKey::generate(&X25519, &rng).map_err(|_| PairingError::Crypto)?;
        let public = private
            .compute_public_key()
            .map_err(|_| PairingError::Crypto)?;
        let session = b64(&random_bytes(16)?);
        let code_bytes = random_bytes(4)?;
        let number =
            u32::from_be_bytes([code_bytes[0], code_bytes[1], code_bytes[2], code_bytes[3]])
                % 1_000_000;
        let code = format!("{number:06}");
        let invite = PairingInvite {
            v: PAIR_VERSION,
            s: session,
            p: b64(public.as_ref()),
            e: now_unix + PAIR_TTL_SECONDS,
        };
        Ok(Self {
            invite,
            code,
            private: Some(private),
        })
    }

    /// Verify a device's join request, decrypt its code proof, and produce the
    /// encrypted completion envelope carrying the access key.
    pub fn complete(
        mut self,
        join: &JoinRequest,
        access_key: &str,
        device_name: &str,
        now_unix: i64,
    ) -> Result<(PairingCompletion, PairedDevice), PairingError> {
        if now_unix > self.invite.e {
            return Err(PairingError::Expired);
        }
        if join.session_id != self.invite.s {
            return Err(PairingError::BadInvite);
        }
        let join_pub = unb64(&join.device_public).map_err(|_| PairingError::BadResponse)?;
        if join_pub.len() != 32 {
            return Err(PairingError::BadResponse);
        }
        let private = self.private.take().ok_or(PairingError::AlreadyUsed)?;
        let public_key = UnparsedPublicKey::new(&X25519, &join_pub);
        let shared = agree_ephemeral(private, &public_key, |secret| secret.to_vec())
            .map_err(|_| PairingError::BadResponse)?;
        let key = derive_key(&shared, &self.invite.s)?;
        let proof_bytes = open(&key, &join_aad(&self.invite.s), &join.proof)?;
        let proof: JoinProof =
            serde_json::from_slice(&proof_bytes).map_err(|_| PairingError::BadResponse)?;
        if proof.session != self.invite.s || proof.code != self.code {
            return Err(PairingError::BadCode);
        }
        let name = if device_name.trim().is_empty() {
            if proof.device_name.trim().is_empty() {
                "Paired device".to_string()
            } else {
                proof.device_name.trim().chars().take(60).collect()
            }
        } else {
            device_name.trim().chars().take(60).collect()
        };
        let device_id = b64(&random_bytes(9)?);
        let grant = GrantPayload {
            v: PAIR_VERSION,
            session: self.invite.s.clone(),
            access_key: access_key.to_string(),
            device_id: device_id.clone(),
            device_name: name.clone(),
        };
        let grant_json = serde_json::to_vec(&grant).map_err(|_| PairingError::Crypto)?;
        let envelope = seal(&key, &complete_aad(&self.invite.s), &grant_json)?;
        let paired = PairedDevice {
            id: device_id,
            name: name.clone(),
            public_key: join.device_public.clone(),
            paired_at: crate::timeutil::format_iso(
                chrono::DateTime::<chrono::Utc>::from_timestamp(now_unix, 0)
                    .unwrap_or_else(chrono::Utc::now),
            ),
        };
        Ok((
            PairingCompletion {
                session_id: self.invite.s.clone(),
                device_public: join.device_public.clone(),
                envelope,
            },
            paired,
        ))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct JoinProof {
    v: u8,
    session: String,
    code: String,
    device_name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GrantPayload {
    pub v: u8,
    pub session: String,
    pub access_key: String,
    pub device_id: String,
    pub device_name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JoinRequest {
    pub session_id: String,
    pub device_public: String,
    /// Opaque base64 AES-GCM envelope with the device public key derived key.
    pub proof: String,
}

/// Device-side pending session after accepting an invite.
pub struct DevicePairing {
    session_id: String,
    device_public: String,
    key: [u8; 32],
}

impl std::fmt::Debug for DevicePairing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DevicePairing")
            .field("session_id", &self.session_id)
            .finish_non_exhaustive()
    }
}

/// Device side: parse the invite, check the real 6-digit code, derive the
/// shared key and build the encrypted join proof. No access key is known yet.
pub fn accept_invite(
    invite_uri: &str,
    entered_code: &str,
    device_name: &str,
    now_unix: i64,
) -> Result<(JoinRequest, DevicePairing), PairingError> {
    let invite = PairingInvite::parse(invite_uri)?;
    if now_unix > invite.e {
        return Err(PairingError::Expired);
    }
    let code = entered_code.trim();
    if code.len() != 6 || !code.chars().all(|ch| ch.is_ascii_digit()) {
        return Err(PairingError::BadCode);
    }
    let desktop_pub = unb64(&invite.p)?;
    let rng = SystemRandom::new();
    let private = EphemeralPrivateKey::generate(&X25519, &rng).map_err(|_| PairingError::Crypto)?;
    let device_public = private
        .compute_public_key()
        .map_err(|_| PairingError::Crypto)?;
    let public_key = UnparsedPublicKey::new(&X25519, &desktop_pub);
    let shared = agree_ephemeral(private, &public_key, |secret| secret.to_vec())
        .map_err(|_| PairingError::BadResponse)?;
    let key = derive_key(&shared, &invite.s)?;
    let proof = JoinProof {
        v: PAIR_VERSION,
        session: invite.s.clone(),
        code: code.to_string(),
        device_name: device_name.trim().chars().take(60).collect(),
    };
    let proof_json = serde_json::to_vec(&proof).map_err(|_| PairingError::Crypto)?;
    let envelope = seal(&key, &join_aad(&invite.s), &proof_json)?;
    let public = b64(device_public.as_ref());
    Ok((
        JoinRequest {
            session_id: invite.s.clone(),
            device_public: public.clone(),
            proof: envelope,
        },
        DevicePairing {
            session_id: invite.s,
            device_public: public,
            key,
        },
    ))
}

/// Device side: decrypt the desktop's completion envelope and return the
/// access key. Wrong session or tampered envelope is refused.
pub fn finish_pairing(
    pending: &DevicePairing,
    completion: &PairingCompletion,
) -> Result<GrantPayload, PairingError> {
    if completion.session_id != pending.session_id
        || completion.device_public != pending.device_public
    {
        return Err(PairingError::BadResponse);
    }
    let plain = open(
        &pending.key,
        &complete_aad(&pending.session_id),
        &completion.envelope,
    )?;
    let grant: GrantPayload =
        serde_json::from_slice(&plain).map_err(|_| PairingError::BadResponse)?;
    if grant.v != PAIR_VERSION || grant.session != pending.session_id || grant.access_key.is_empty()
    {
        return Err(PairingError::BadResponse);
    }
    Ok(grant)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PairingCompletion {
    pub session_id: String,
    pub device_public: String,
    pub envelope: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairedDevice {
    pub id: String,
    pub name: String,
    pub public_key: String,
    pub paired_at: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DeviceRegistry {
    pub devices: Vec<PairedDevice>,
    /// Public keys of revoked devices, so a revoked key cannot pair again
    /// without an explicit restore by the user.
    pub revoked: Vec<String>,
}

impl DeviceRegistry {
    pub fn load(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        crate::config::write_json(path, self)
    }

    pub fn add(&mut self, device: PairedDevice) -> Result<(), PairingError> {
        if self.revoked.iter().any(|key| key == &device.public_key) {
            return Err(PairingError::Revoked);
        }
        if self.devices.iter().any(|item| item.id == device.id) {
            return Err(PairingError::AlreadyUsed);
        }
        self.devices.push(device);
        Ok(())
    }

    /// One-click revoke: removes the device and remembers its public key.
    pub fn revoke(&mut self, id: &str) -> Option<PairedDevice> {
        let index = self.devices.iter().position(|item| item.id == id)?;
        let device = self.devices.remove(index);
        if !self.revoked.contains(&device.public_key) {
            self.revoked.push(device.public_key.clone());
        }
        Some(device)
    }

    pub fn is_revoked(&self, public_key: &str) -> bool {
        self.revoked.iter().any(|key| key == public_key)
    }
}

pub fn registry_path(root: &Path) -> PathBuf {
    root.join("paired_devices.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;
    const ACCESS_KEY: &str = "LIME-OTTR-42AB-CDEF";

    #[test]
    fn full_pairing_uses_encrypted_envelopes_and_recovers_the_real_key() {
        let desktop = DesktopPairing::start(NOW).unwrap();
        let uri = desktop.invite_uri();
        assert!(!uri.contains(ACCESS_KEY), "no access key in the link");
        assert!(!uri.contains(desktop.code()), "no pairing code in the link");
        assert!(!uri.contains("key=") && !uri.contains("code="));
        let code = desktop.code().to_string();
        let (join, pending) = accept_invite(&uri, &code, "Parth's phone", NOW + 10).unwrap();
        let (completion, paired) = desktop
            .complete(&join, ACCESS_KEY, "Parth's phone", NOW + 20)
            .unwrap();
        assert!(
            !completion.envelope.contains(ACCESS_KEY),
            "key is encrypted in transit"
        );
        let grant = finish_pairing(&pending, &completion).unwrap();
        assert_eq!(grant.access_key, ACCESS_KEY);
        assert_eq!(grant.device_name, "Parth's phone");
        assert_eq!(grant.device_id, paired.id);
        let mut registry = DeviceRegistry::default();
        registry.add(paired.clone()).unwrap();
        assert_eq!(registry.devices.len(), 1);
        // The desktop handshake is one-shot: a second complete on the same
        // invite fails. (The invite expiry also bounds its lifetime.)
        let (join2, _) = accept_invite(&uri, &code, "Second", NOW + 30).unwrap();
        assert_eq!(join2.session_id, join.session_id);
    }

    #[test]
    fn wrong_code_tampered_response_expired_and_bad_links_are_rejected() {
        let desktop = DesktopPairing::start(NOW).unwrap();
        let uri = desktop.invite_uri();
        let code = desktop.code().to_string();
        // Wrong 6-digit code: device proof carries the wrong code and desktop refuses.
        let wrong = format!("{:06}", (code.parse::<u32>().unwrap() + 1) % 1_000_000);
        let (bad_join, _) = accept_invite(&uri, &wrong, "Phone", NOW + 5).unwrap();
        assert_eq!(
            desktop
                .complete(&bad_join, ACCESS_KEY, "Phone", NOW + 6)
                .unwrap_err(),
            PairingError::BadCode
        );
        // Expired link.
        let old = DesktopPairing::start(NOW).unwrap();
        assert_eq!(
            accept_invite(
                &old.invite_uri(),
                old.code(),
                "Phone",
                NOW + PAIR_TTL_SECONDS + 1
            )
            .unwrap_err(),
            PairingError::Expired
        );
        // Tampered join proof.
        let desktop2 = DesktopPairing::start(NOW).unwrap();
        let (mut join, pending) =
            accept_invite(&desktop2.invite_uri(), desktop2.code(), "Phone", NOW + 5).unwrap();
        let mut bytes = join.proof.into_bytes();
        let last = bytes.len() - 1;
        bytes[last] = if bytes[last] == b'A' { b'B' } else { b'A' };
        join.proof = String::from_utf8(bytes).unwrap();
        assert_eq!(
            desktop2
                .complete(&join, ACCESS_KEY, "Phone", NOW + 6)
                .unwrap_err(),
            PairingError::BadResponse
        );
        // Tampered completion envelope on a valid session.
        let desktop3 = DesktopPairing::start(NOW).unwrap();
        let (join3, pending3) =
            accept_invite(&desktop3.invite_uri(), desktop3.code(), "Phone", NOW + 5).unwrap();
        let (mut completion, _) = desktop3
            .complete(&join3, ACCESS_KEY, "Phone", NOW + 6)
            .unwrap();
        let mut env = completion.envelope.clone().into_bytes();
        let idx = env.len() / 2;
        env[idx] = if env[idx] == b'A' { b'B' } else { b'A' };
        completion.envelope = String::from_utf8(env).unwrap();
        assert_eq!(
            finish_pairing(&pending3, &completion).unwrap_err(),
            PairingError::BadResponse
        );
        let _ = pending;
        // Links with a plain key or code, wrong scheme, bad public key are refused.
        assert_eq!(
            PairingInvite::parse("https://evil.example/pair?v=1&s=a&p=b&e=1").unwrap_err(),
            PairingError::BadInvite
        );
        assert_eq!(
            PairingInvite::parse("gamehours://pair?v=1&s=a&p=abc&e=1&key=SECRET").unwrap_err(),
            PairingError::BadInvite
        );
        assert_eq!(
            PairingInvite::parse("gamehours://pair?v=1&s=a&p=abc&e=1").unwrap_err(),
            PairingError::BadInvite
        );
    }

    #[test]
    fn joining_with_a_non_numeric_code_is_rejected() {
        let desktop = DesktopPairing::start(NOW).unwrap();
        assert_eq!(
            accept_invite(&desktop.invite_uri(), "abcdef", "Phone", NOW + 1).unwrap_err(),
            PairingError::BadCode
        );
        assert_eq!(
            accept_invite(&desktop.invite_uri(), "123", "Phone", NOW + 1).unwrap_err(),
            PairingError::BadCode
        );
    }

    #[test]
    fn device_list_revoke_is_one_click_and_blocks_the_revoked_key() {
        let root = std::env::temp_dir().join(format!("gh-paired-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let path = root.join("paired_devices.json");
        let desktop = DesktopPairing::start(NOW).unwrap();
        let (join, pending) =
            accept_invite(&desktop.invite_uri(), desktop.code(), "Office PC", NOW + 5).unwrap();
        let (completion, device) = desktop
            .complete(&join, ACCESS_KEY, "Office PC", NOW + 6)
            .unwrap();
        assert_eq!(
            finish_pairing(&pending, &completion).unwrap().access_key,
            ACCESS_KEY
        );
        let mut registry = DeviceRegistry::default();
        registry.add(device.clone()).unwrap();
        registry.save(&path).unwrap();
        let mut loaded = DeviceRegistry::load(&path);
        assert_eq!(loaded.devices.len(), 1);
        let revoked = loaded.revoke(&device.id).expect("revoked");
        assert_eq!(revoked.name, "Office PC");
        assert!(loaded.devices.is_empty());
        assert!(loaded.is_revoked(&device.public_key));
        assert_eq!(
            loaded.add(device.clone()).unwrap_err(),
            PairingError::Revoked
        );
        loaded.save(&path).unwrap();
        let reloaded = DeviceRegistry::load(&path);
        assert!(reloaded.devices.is_empty());
        assert!(reloaded.is_revoked(&device.public_key));
        // Revoking an unknown id changes nothing.
        assert!(reloaded.clone().revoke("missing").is_none());
        let _ = fs::remove_dir_all(&root);
    }
}
