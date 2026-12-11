use crate::config::{ChainBalance, DonationsData, GoalProgress, GoalsFile};
use reqwest::blocking::Client;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::time::Duration;

const USDC_ETH: &str = "0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48";
const USDT_TRON: &str = "TR7NHqjeKQxGTCi8q8ZY4pL8otSzgjLj6t";

#[derive(Debug, Clone, Copy, Default)]
pub struct Prices {
    pub btc: f64,
    pub eth: f64,
    pub sol: f64,
    pub ton: f64,
}

pub struct Checker {
    client: Client,
    evm_rpc: String,
    sol_rpc: String,
    ton_api_key: Option<String>,
}

impl Checker {
    pub fn new(evm_rpc: String, sol_rpc: String) -> Result<Self, String> {
        let client = Client::builder()
            .timeout(Duration::from_secs(20))
            .user_agent("crypto-goals/0.1.0")
            .build()
            .map_err(|e| e.to_string())?;
        let ton_api_key = std::env::var("TONCENTER_API_KEY").ok().filter(|s| !s.trim().is_empty());
        Ok(Self { client, evm_rpc, sol_rpc, ton_api_key })
    }

    pub fn fetch_prices(&self) -> Result<Prices, String> {
        let url = "https://api.coingecko.com/api/v3/simple/price?ids=bitcoin,ethereum,solana,the-open-network&vs_currencies=usd";
        let v: Value = self.client.get(url).send().map_err(|e| e.to_string())?.json().map_err(|e| e.to_string())?;
        Ok(Prices {
            btc: v["bitcoin"]["usd"].as_f64().unwrap_or(0.0),
            eth: v["ethereum"]["usd"].as_f64().unwrap_or(0.0),
            sol: v["solana"]["usd"].as_f64().unwrap_or(0.0),
            ton: v["the-open-network"]["usd"].as_f64().unwrap_or(0.0),
        })
    }

    pub fn check_file(&self, file: &GoalsFile) -> Result<DonationsData, String> {
        let prices = match self.fetch_prices() {
            Ok(p) => p,
            Err(e) => {
                eprintln!("warning: could not fetch USD prices ({e}); native USD values will be 0");
                Prices::default()
            }
        };

        let mut maintainer_usd = None;
        if let Some(m) = &file.maintainer {
            let (_, total) = self.check_addresses(&m.addresses, &prices);
            maintainer_usd = Some(total);
        }

        let mut goals = Vec::with_capacity(file.goals.len());
        for g in &file.goals {
            let addrs: BTreeMap<String, String> = g
                .addresses
                .iter()
                .map(|(k, v)| (k.clone(), v.address.clone()))
                .collect();
            let (chains, raised_usd) = self.check_addresses(&addrs, &prices);
            goals.push(GoalProgress {
                id: g.id.clone(),
                name: g.name.clone(),
                target_usd: g.target_usd,
                raised_usd,
                chains,
            });
        }

        Ok(DonationsData {
            updated_at: chrono::Utc::now().to_rfc3339(),
            maintainer_usd,
            goals,
        })
    }

    fn check_addresses(
        &self,
        addrs: &BTreeMap<String, String>,
        prices: &Prices,
    ) -> (BTreeMap<String, ChainBalance>, f64) {
        let mut chains: BTreeMap<String, ChainBalance> = BTreeMap::new();
        let mut total = 0.0;

        for (chain, addr) in addrs {
            let res = match chain.as_str() {
                "btc" => self.btc(addr).map(|a| (a, a * prices.btc)),
                "evm" => self.evm(addr, prices),
                "tron" => self.tron_usdt(addr),
                "solana" => self.sol(addr).map(|a| (a, a * prices.sol)),
                "ton" => self.ton(addr).map(|a| (a, a * prices.ton)),
                "monero" => continue,
                other => {
                    eprintln!("warning: unknown chain {other}");
                    continue;
                }
            };
            match res {
                Ok((amount, usd)) => {
                    total += usd;
                    let key = if chain == "evm" { "evm_usdc".to_string() } else { chain.clone() };
                    if chain == "evm" {
                        if let Some(prev) = chains.get_mut(&key) {
                            prev.amount += amount;
                            prev.usd += usd;
                        } else {
                            chains.insert(key, ChainBalance { amount, usd });
                        }
                    } else {
                        chains.insert(chain.clone(), ChainBalance { amount, usd });
                    }
                }
                Err(e) => eprintln!("warning: {chain} ({addr}): {e}"),
            }
        }
        (chains, total)
    }

    fn btc(&self, addr: &str) -> Result<f64, String> {
        let v: Value = self
            .client
            .get(format!("https://mempool.space/api/address/{addr}"))
            .send()
            .and_then(|r| r.error_for_status())
            .map_err(|e| e.to_string())?
            .json()
            .map_err(|e| e.to_string())?;
        let cs = &v["chain_stats"];
        let ms = &v["mempool_stats"];
        let sats = (cs["funded_txo_sum"].as_i64().unwrap_or(0) - cs["spent_txo_sum"].as_i64().unwrap_or(0))
            + (ms["funded_txo_sum"].as_i64().unwrap_or(0) - ms["spent_txo_sum"].as_i64().unwrap_or(0));
        Ok(sats as f64 / 1e8)
    }

    fn evm(&self, addr: &str, prices: &Prices) -> Result<(f64, f64), String> {
        let eth_wei = self.rpc_call(&self.evm_rpc, "eth_getBalance", json!([addr, "latest"]))?;
        let eth = u256_hex_to_f64(&eth_wei) / 1e18;

        let clean = addr.trim_start_matches("0x");
        let mut calldata = String::from("0x70a08231");
        for _ in 0..12 {
            calldata.push_str("00");
        }
        calldata.push_str(clean);
        let usdc_raw = self.rpc_call(
            &self.evm_rpc,
            "eth_call",
            json!([{ "to": USDC_ETH, "data": calldata }, "latest"]),
        )?;
        let usdc = u256_hex_to_f64(&usdc_raw) / 1e6;

        let amount = eth + usdc;
        let usd = eth * prices.eth + usdc;
        Ok((amount, usd))
    }

    fn rpc_call(&self, url: &str, method: &str, params: Value) -> Result<String, String> {
        let v: Value = self
            .client
            .post(url)
            .json(&json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }))
            .send()
            .and_then(|r| r.error_for_status())
            .map_err(|e| e.to_string())?
            .json()
            .map_err(|e| e.to_string())?;
        if let Some(err) = v.get("error") {
            return Err(err.to_string());
        }
        v["result"]
            .as_str()
            .map(|s| s.to_string())
            .ok_or_else(|| format!("unexpected RPC response: {v}"))
    }

    fn tron_usdt(&self, addr: &str) -> Result<(f64, f64), String> {
        let v: Value = self
            .client
            .get(format!("https://apilist.tronscanapi.com/api/account?address={addr}"))
            .send()
            .and_then(|r| r.error_for_status())
            .map_err(|e| e.to_string())?
            .json()
            .map_err(|e| e.to_string())?;
        let mut amount = 0.0;
        if let Some(arr) = v["trc20token_balances"].as_array() {
            for t in arr {
                if t["tokenId"].as_str() == Some(USDT_TRON) {
                    let raw = t["balance"].as_str().unwrap_or("0").parse::<f64>().unwrap_or(0.0);
                    let dec = t["tokenDecimal"].as_u64().unwrap_or(6);
                    amount = raw / 10f64.powi(dec as i32);
                }
            }
        }
        Ok((amount, amount))
    }

    fn sol(&self, addr: &str) -> Result<f64, String> {
        let v: Value = self
            .client
            .post(&self.sol_rpc)
            .json(&json!({ "jsonrpc": "2.0", "id": 1, "method": "getBalance", "params": [addr] }))
            .send()
            .and_then(|r| r.error_for_status())
            .map_err(|e| e.to_string())?
            .json()
            .map_err(|e| e.to_string())?;
        let lamports = v["result"]["value"].as_u64().ok_or_else(|| format!("unexpected Solana response: {v}"))?;
        Ok(lamports as f64 / 1e9)
    }

    fn ton(&self, addr: &str) -> Result<f64, String> {
        std::thread::sleep(Duration::from_millis(400));
        let mut req = self
            .client
            .get(format!("https://toncenter.com/api/v2/getAddressBalance?address={addr}"));
        if let Some(key) = &self.ton_api_key {
            req = req.header("X-API-Key", key);
        }
        let v: Value = req
            .send()
            .and_then(|r| r.error_for_status())
            .map_err(|e| e.to_string())?
            .json()
            .map_err(|e| e.to_string())?;
        let nano = v["result"].as_str().unwrap_or("0").parse::<f64>().map_err(|e| e.to_string())?;
        Ok(nano / 1e9)
    }
}

fn u256_hex_to_f64(hex_str: &str) -> f64 {
    let s = hex_str.trim_start_matches("0x");
    if s.is_empty() {
        return 0.0;
    }
    let mut val = 0.0;
    for ch in s.chars() {
        let d = ch.to_digit(16).unwrap_or(0) as f64;
        val = val * 16.0 + d;
    }
    val
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hex_balances() {
        assert_eq!(u256_hex_to_f64("0x0"), 0.0);
        assert_eq!(u256_hex_to_f64("0xde0b6b3a7640000"), 1e18);
        assert_eq!(u256_hex_to_f64(""), 0.0);
    }
}
