use serde::Deserialize;

/// Represents the confirmation status of a UTXO from mempool.space
#[derive(Debug, Deserialize)]
pub struct UtxoStatus {
    pub confirmed: bool,
    pub block_height: Option<u32>,
}

/// Represents an Unspent Transaction Output (UTXO) from mempool.space
#[derive(Debug, Deserialize)]
pub struct MempoolUtxo {
    pub txid: String,
    pub vout: u32,
    pub status: UtxoStatus,
    pub value: u64,
}

pub struct ChainClient {
    base_url: String,
}

impl ChainClient {
    /// Initialize the client. We support both mainnet and testnet.
    pub fn new(is_testnet: bool) -> Self {
        let base_url = if is_testnet {
            "https://mempool.space/testnet/api".to_string()
        } else {
            "https://mempool.space/api".to_string()
        };

        Self { base_url }
    }

    /// Fetches all unspent outputs for our P2WSH vault address.
    pub fn get_utxos(&self, address: &str) -> Result<Vec<MempoolUtxo>, String> {
        let url = format!("{}/address/{}/utxo", self.base_url, address);

        let resp = ureq::get(&url)
            .call()
            .map_err(|e| format!("HTTP request failed: {}", e))?;

        let utxos: Vec<MempoolUtxo> = resp
            .into_json()
            .map_err(|e| format!("Failed to parse UTXO JSON: {}", e))?;

        Ok(utxos)
    }

    /// Gets the current block height. We use this to calculate how close the timelock is to expiring.
    pub fn get_block_tip_height(&self) -> Result<u32, String> {
        let url = format!("{}/blocks/tip/height", self.base_url);

        let resp = ureq::get(&url)
            .call()
            .map_err(|e| format!("HTTP request failed: {}", e))?;

        let height_str = resp
            .into_string()
            .map_err(|e| format!("Failed to read response: {}", e))?;

        height_str
            .parse::<u32>()
            .map_err(|e| format!("Failed to parse block height: {}", e))
    }

    /// Pushes a fully signed raw transaction hex to the network.
    pub fn broadcast_tx(&self, tx_hex: &str) -> Result<String, String> {
        let url = format!("{}/tx", self.base_url);

        let resp = ureq::post(&url)
            .send_string(tx_hex)
            .map_err(|e| format!("Broadcast failed: {}", e))?;

        resp.into_string()
            .map_err(|e| format!("Failed to read broadcast response: {}", e))
    }
}
