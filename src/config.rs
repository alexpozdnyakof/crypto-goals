use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Deserialize)]
pub struct GoalsSpec {
    #[serde(default)]
    pub maintainer: Option<MaintainerSpec>,
    pub goals: Vec<GoalSpec>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MaintainerSpec {
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub btc: Option<String>,
    #[serde(default)]
    pub evm: Option<String>,
    #[serde(default)]
    pub tron: Option<String>,
    #[serde(default)]
    pub solana: Option<String>,
    #[serde(default)]
    pub ton: Option<String>,
    #[serde(default)]
    pub monero: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GoalSpec {
    pub id: String,
    pub name: String,
    pub target_usd: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DerivedAddress {
    pub address: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoalEntry {
    pub id: String,
    pub name: String,
    pub target_usd: f64,
    pub addresses: BTreeMap<String, DerivedAddress>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoalsFile {
    pub version: u32,
    pub generated_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub maintainer: Option<MaintainerEntry>,
    pub goals: Vec<GoalEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaintainerEntry {
    pub note: String,
    pub addresses: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChainBalance {
    pub amount: f64,
    pub usd: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoalProgress {
    pub id: String,
    pub name: String,
    pub target_usd: f64,
    pub raised_usd: f64,
    pub chains: BTreeMap<String, ChainBalance>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DonationsData {
    pub updated_at: String,
    pub maintainer_usd: Option<f64>,
    pub goals: Vec<GoalProgress>,
}
