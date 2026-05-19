use crate::client::ChainClient;
use std::thread::sleep;
use std::time::Duration;

pub struct VaultDaemon<'a> {
    client: &'a ChainClient,
    vault_address: String,
    delay_blocks: u32,
    alert_threshold_blocks: u32,
    poll_interval: Duration,
}

impl<'a> VaultDaemon<'a> {
    pub fn new(
        client: &'a ChainClient,
        vault_address: String,
        delay_blocks: u32,
        alert_threshold_blocks: u32,
        poll_interval_secs: u64,
    ) -> Self {
        Self {
            client,
            vault_address,
            delay_blocks,
            alert_threshold_blocks,
            poll_interval: Duration::from_secs(poll_interval_secs),
        }
    }

    /// Starts the infinite monitoring loop. This function never returns unless the process is killed.
    pub fn run_forever(&self) {
        println!(
            "Watchtower Daemon started for vault: {}",
            self.vault_address
        );
        println!("Checking every {} seconds...", self.poll_interval.as_secs());

        loop {
            // 1. Fetch current block height safely
            let current_height = match self.client.get_block_tip_height() {
                Ok(h) => h,
                Err(e) => {
                    eprintln!("Network warning (Height): {}. Retrying later...", e);
                    sleep(self.poll_interval);
                    continue; // Skip the rest of the loop and try again
                }
            };

            // 2. Fetch UTXOs safely
            let utxos = match self.client.get_utxos(&self.vault_address) {
                Ok(u) => u,
                Err(e) => {
                    eprintln!("Network warning (UTXOs): {}. Retrying later...", e);
                    sleep(self.poll_interval);
                    continue;
                }
            };

            // 3. Process the state
            if utxos.is_empty() {
                println!(
                    "[Block {}] Vault is currently empty. Waiting for deposits...",
                    current_height
                );
            } else {
                let utxo = &utxos[0];

                if !utxo.status.confirmed {
                    println!(
                        "[Block {}] UTXO is unconfirmed. Time-lock has not started.",
                        current_height
                    );
                } else {
                    let utxo_height = utxo.status.block_height.unwrap();
                    let blocks_passed = current_height.saturating_sub(utxo_height);

                    let blocks_remaining = self.delay_blocks.saturating_sub(blocks_passed);

                    println!(
                        "[Block {}] Time-lock status: {} blocks passed, {} blocks remaining.",
                        current_height, blocks_passed, blocks_remaining
                    );

                    // 4. The Alert Mechanism
                    if blocks_remaining <= self.alert_threshold_blocks {
                        self.trigger_alert(blocks_remaining);
                    }
                }
            }

            // Sleep until the next cycle
            sleep(self.poll_interval);
        }
    }

    fn trigger_alert(&self, blocks_remaining: u32) {
        println!("\n\x07 ================= CRITICAL ALERT ================= ");
        println!("DANGER: Vault time-lock is expiring soon!");
        println!(
            "Only {} blocks remaining until backup owner can sweep funds.",
            blocks_remaining
        );
        println!("ACTION REQUIRED: Run `por-vault refresh` immediately.");
        println!(" ================================================== \n");
    }
}
