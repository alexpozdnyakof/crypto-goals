use crate::config::{DerivedAddress, GoalEntry, GoalsFile, GoalsSpec, MaintainerEntry};
use crate::ton;
use bech32::segwit::encode_v0;
use bech32::Hrp;
use bip39::Mnemonic;
use coins_bip32::path::DerivationPath;
use coins_bip32::prelude::*;
use ed25519_dalek::SigningKey;
use sha2::Sha256;
use slip10_ed25519::derive_ed25519_private_key;
use tiny_keccak::{Hasher, Keccak};
#[cfg(test)]
use ton_address::Address as TonAddress;

#[derive(Debug, Default)]
pub struct VerifyAddrs {
    pub btc: Option<String>,
    pub evm: Option<String>,
    pub tron: Option<String>,
    pub solana: Option<String>,
    pub ton: Option<String>,
}

pub fn derive_goals(
    spec: &GoalsSpec,
    mnemonic_phrase: &str,
    verify: &VerifyAddrs,
) -> Result<GoalsFile, String> {
    let mnemonic = Mnemonic::parse(mnemonic_phrase.trim()).map_err(|e| format!("invalid mnemonic: {e}"))?;
    let seed = mnemonic.to_seed("");
    let root = XPriv::root_from_seed(&seed, None).map_err(|e| e.to_string())?;

    let checks = [
        ("BTC", &verify.btc, btc_address(&root, 0)?),
        ("EVM", &verify.evm, evm_address(&root, 0)?),
        ("TRON", &verify.tron, tron_address(&root, 0)?),
        ("Solana", &verify.solana, solana_address(&seed, 0)?),
        ("TON", &verify.ton, ton_address(&seed, 0)?),
    ];
    for (label, expected, actual) in checks {
        if let Some(exp) = expected {
            if !actual.eq_ignore_ascii_case(exp.trim()) {
                return Err(format!(
                    "{label} index 0 mismatch:\n  derived: {actual}\n  Trust:   {}",
                    exp.trim()
                ));
            }
        }
    }

    let mut goals = Vec::with_capacity(spec.goals.len());
    for (i, g) in spec.goals.iter().enumerate() {
        let i = u32::try_from(i).map_err(|_| "too many goals")?;
        let mut addresses = std::collections::BTreeMap::new();
        addresses.insert(
            "btc".into(),
            DerivedAddress {
                address: btc_address(&root, i)?,
                path: format!("m/84'/0'/0'/0/{i}"),
            },
        );
        addresses.insert(
            "evm".into(),
            DerivedAddress {
                address: evm_address(&root, i)?,
                path: format!("m/44'/60'/0'/0/{i}"),
            },
        );
        addresses.insert(
            "tron".into(),
            DerivedAddress {
                address: tron_address(&root, i)?,
                path: format!("m/44'/195'/0'/0/{i}"),
            },
        );
        addresses.insert(
            "solana".into(),
            DerivedAddress {
                address: solana_address(&seed, i)?,
                path: format!("m/44'/501'/0'/{i}'"),
            },
        );
        addresses.insert(
            "ton".into(),
            DerivedAddress {
                address: ton_address(&seed, i)?,
                path: format!("m/44'/607'/{i}'"),
            },
        );
        goals.push(GoalEntry {
            id: g.id.clone(),
            name: g.name.clone(),
            target_usd: g.target_usd,
            addresses,
        });
    }

    let maintainer = spec.maintainer.as_ref().map(|m| {
        let mut addresses = std::collections::BTreeMap::new();
        for (k, v) in [
            ("btc", &m.btc),
            ("evm", &m.evm),
            ("tron", &m.tron),
            ("solana", &m.solana),
            ("ton", &m.ton),
            ("monero", &m.monero),
        ] {
            if let Some(addr) = v {
                addresses.insert(k.to_string(), addr.clone());
            }
        }
        MaintainerEntry {
            note: m.note.clone(),
            addresses,
        }
    });

    Ok(GoalsFile {
        version: 1,
        generated_at: chrono::Utc::now().to_rfc3339(),
        maintainer,
        goals,
    })
}

fn btc_address(root: &XPriv, i: u32) -> Result<String, String> {
    let path: DerivationPath = format!("m/84'/0'/0'/0/{i}").parse().map_err(|e| format!("{e:?}"))?;
    let child = root.derive_path(&path).map_err(|e| e.to_string())?;
    let compressed = child.verify_key().to_sec1_bytes();
    let hash160 = bitcoin_hash160(&compressed);
    encode_v0(Hrp::parse("bc").map_err(|e| e.to_string())?, &hash160).map_err(|e| e.to_string())
}

fn keccak256(data: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    let mut k = Keccak::v256();
    k.update(data);
    k.finalize(&mut out);
    out
}

fn bitcoin_hash160(data: &[u8]) -> [u8; 20] {
    use ripemd::{Digest as RipeDigest, Ripemd160};
    let sha = Sha256::digest(data);
    Ripemd160::digest(sha).into()
}

fn eip55(hex_addr: &str) -> String {
    let lower = hex_addr.to_lowercase();
    let hash = keccak256(lower.as_bytes());
    let mut out = String::from("0x");
    for (i, ch) in lower.chars().enumerate() {
        if ch.is_ascii_alphabetic() {
            let nibble = if i % 2 == 0 { hash[i / 2] >> 4 } else { hash[i / 2] & 0x0f };
            if nibble >= 8 {
                out.push(ch.to_ascii_uppercase());
                continue;
            }
        }
        out.push(ch);
    }
    out
}

fn secp256k1_eth_bytes(root: &XPriv, coin: u32, i: u32) -> Result<[u8; 20], String> {
    let path: DerivationPath = format!("m/44'/{coin}'/0'/0/{i}").parse().map_err(|e| format!("{e:?}"))?;
    let child = root.derive_path(&path).map_err(|e| e.to_string())?;
    let xpub = child.verify_key();
    let vk: &k256::ecdsa::VerifyingKey = xpub.as_ref();
    let point = vk.to_sec1_point(false);
    let hash = keccak256(&point.as_bytes()[1..]);
    let mut out = [0u8; 20];
    out.copy_from_slice(&hash[12..]);
    Ok(out)
}

fn evm_address(root: &XPriv, i: u32) -> Result<String, String> {
    let raw = secp256k1_eth_bytes(root, 60, i)?;
    Ok(eip55(&hex::encode(raw)))
}

fn tron_address(root: &XPriv, i: u32) -> Result<String, String> {
    let raw = secp256k1_eth_bytes(root, 195, i)?;
    let mut payload = Vec::with_capacity(21);
    payload.push(0x41);
    payload.extend_from_slice(&raw);
    Ok(bs58::encode(payload).with_check().into_string())
}

fn solana_address(seed: &[u8; 64], i: u32) -> Result<String, String> {
    let priv_key = derive_ed25519_private_key(seed, &[44, 501, 0, i]);
    let sk = SigningKey::from_bytes(&priv_key);
    Ok(bs58::encode(sk.verifying_key().to_bytes()).into_string())
}

fn ton_address(seed: &[u8; 64], i: u32) -> Result<String, String> {
    let priv_key = derive_ed25519_private_key(seed, &[44, 607, i]);
    let sk = SigningKey::from_bytes(&priv_key);
    let pk: [u8; 32] = sk.verifying_key().to_bytes();
    ton::wallet_v4r2_address(&pk)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::GoalSpec;

    const TEST_MNEMONIC: &str = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";

    #[test]
    fn derives_trust_compatible_addresses() {
        let spec = GoalsSpec {
            maintainer: None,
            goals: vec![GoalSpec {
                id: "test".into(),
                name: "Test".into(),
                target_usd: 10.0,
            }],
        };
        let out = derive_goals(&spec, TEST_MNEMONIC, &VerifyAddrs::default()).unwrap();
        let addrs = &out.goals[0].addresses;
        for (k, v) in addrs {
            println!("{k}: {} ({})", v.address, v.path);
        }

        // Official BIP-84 test vector (account 0, address 0)
        assert_eq!(addrs["btc"].address, "bc1qcr8te4kr609gcawutmrza0j4xv80jy8z306fyu");
        // MetaMask / Hardhat / Anvil well-known account #0
        assert_eq!(addrs["evm"].address, "0x9858EfFD232B4033E47d90003D41EC34EcaEda94");
        assert!(addrs["ton"].address.starts_with("UQ"));
        let decoded = TonAddress::from_base64(&addrs["ton"].address, None).unwrap();
        assert!(decoded.is_non_bounceable() && !decoded.is_non_production());
        assert!(addrs["tron"].address.starts_with('T'));
        assert_eq!(addrs["solana"].address.len(), 44);
    }

    #[test]
    fn rejects_mismatched_verification_address() {
        let spec = GoalsSpec {
            maintainer: None,
            goals: vec![GoalSpec {
                id: "test".into(),
                name: "Test".into(),
                target_usd: 10.0,
            }],
        };
        let verify = VerifyAddrs {
            btc: Some("bc1qwrong".into()),
            ..Default::default()
        };
        let err = derive_goals(&spec, TEST_MNEMONIC, &verify).unwrap_err();
        assert!(err.contains("BTC index 0 mismatch"));
    }
}
