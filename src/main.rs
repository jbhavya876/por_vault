use bitcoin::{Address, Amount, Network, OutPoint};
use clap::{Parser, Subcommand};
use secp256k1::SecretKey;
use std::str::FromStr;

// Import our internal modules
mod client;
mod daemon;
mod keys;
mod keystore;
mod scripting;
mod tx;

use client::ChainClient;
use keys::VaultKeypair;

#[derive(Parser)]
#[command(name = "por-vault")]
#[command(about = "A Time-Locked Bitcoin Inheritance Vault")]
struct Cli {
    /// Run on Bitcoin Testnet
    #[arg(long, default_value_t = false)]
    testnet: bool,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Generate a new vault and output the keys and deposit address
    Create {
        /// Number of blocks before the backup key can sweep the funds
        #[arg(long)]
        delay_blocks: u16,
    },
    /// Ping the vault as the primary owner to reset the time-lock
    Refresh {
        #[arg(long)]
        primary_key: String,
        #[arg(long)]
        backup_pubkey: String,
        #[arg(long)]
        delay_blocks: u16,
    },
    /// Sweep the vault as the backup owner (only works if delay_blocks has passed)
    Recover {
        #[arg(long)]
        backup_key: String,
        #[arg(long)]
        primary_pubkey: String,
        #[arg(long)]
        delay_blocks: u16,
        /// The address to send the recovered funds to
        #[arg(long)]
        destination: String,
    },
    /// Start a long-running watchtower to monitor the vault
    Daemon {
        #[arg(long)]
        vault_address: String,
        #[arg(long)]
        delay_blocks: u16,
        /// How many blocks before expiry should we start screaming? (default: 1008 blocks = 1 week)
        #[arg(long, default_value_t = 1008)]
        alert_threshold: u32,
        /// How often to poll the network in seconds (default: 10 minutes)
        #[arg(long, default_value_t = 600)]
        poll_interval: u64,
    },
}

fn main() {
    let cli = Cli::parse();
    let network = if cli.testnet {
        Network::Testnet
    } else {
        Network::Bitcoin
    };
    let client = ChainClient::new(cli.testnet);

    match &cli.command {
        Commands::Create { delay_blocks } => {
            println!("Generating Time-Locked Vault...");
            let primary = VaultKeypair::generate();
            let backup = VaultKeypair::generate();

            let script = scripting::build_vault_script(
                &primary.public,
                &backup.public,
                *delay_blocks as i64,
            );
            let address = scripting::generate_vault_address(&script, network);

            println!("Please enter a strong password to encrypt your Primary Vault Key:");
            let primary_password = rpassword::prompt_password("Primary Password: ").unwrap();

            println!("Please enter a strong password to encrypt your Backup Recovery Key:");
            let backup_password = rpassword::prompt_password("Backup Password: ").unwrap();

            // Encrypt the raw secret strings
            let primary_encrypted = keystore::encrypt_key(
                &primary.secret.display_secret().to_string(),
                &primary_password,
            );
            let backup_encrypted = keystore::encrypt_key(
                &backup.secret.display_secret().to_string(),
                &backup_password,
            );
            // -----------------------------------

            // --- NEW: Generate standard Miniscript Descriptor ---
            let descriptor = format!(
                "wsh(or_d(pk({}),and_v(v:pk({}),older({}))))",
                primary.public, backup.public, delay_blocks
            );

            println!("========================================");
            println!("VAULT CREATED SUCCESSFULLY");
            println!("Deposit Address: {}", address);
            println!("Time-Lock Delay: {} blocks", delay_blocks);
            println!("----------------------------------------");
            println!("ENCRYPTED PRIMARY SECRET: {}", primary_encrypted);
            println!("PRIMARY PUBKEY: {}", primary.public);
            println!("----------------------------------------");
            println!("ENCRYPTED BACKUP SECRET: {}", backup_encrypted);
            println!("BACKUP PUBKEY: {}", backup.public);
            println!("----------------------------------------");
            println!("WALLET IMPORT DESCRIPTOR:");
            println!("{}", descriptor);
            println!("========================================");
        }

        Commands::Refresh {
            primary_key,
            backup_pubkey,
            delay_blocks,
        } => {
            println!("Scanning network for vault UTXOs to refresh...");

            // --- NEW: Secure Decryption ---
            let password = rpassword::prompt_password("Enter Primary Vault Password: ").unwrap();
            let decrypted_hex = match keystore::decrypt_key(primary_key, &password) {
                Ok(k) => k,
                Err(e) => {
                    println!("{}", e);
                    return;
                }
            };

            let sec = SecretKey::from_str(&decrypted_hex).expect("Corrupted secret key payload");
            // ------------------------------

            let backup_pub =
                bitcoin::PublicKey::from_str(backup_pubkey).expect("Invalid backup pubkey format");

            let secp = secp256k1::Secp256k1::new();
            let primary_raw_pub = secp256k1::PublicKey::from_secret_key(&secp, &sec);
            let primary_pub = bitcoin::PublicKey::new(primary_raw_pub);

            let script =
                scripting::build_vault_script(&primary_pub, &backup_pub, *delay_blocks as i64);
            let address = scripting::generate_vault_address(&script, network);

            println!("Target Vault Address: {}", address);

            let utxos = match client.get_utxos(&address.to_string()) {
                Ok(u) => u,
                Err(e) => {
                    println!("Failed to contact network: {}", e);
                    return;
                }
            };

            if utxos.is_empty() {
                println!("No funds found in the vault. Nothing to refresh!");
                return;
            }

            let utxo = &utxos[0];
            let outpoint = OutPoint::from_str(&format!("{}:{}", utxo.txid, utxo.vout)).unwrap();
            let amount = Amount::from_sat(utxo.value);
            let fee = Amount::from_sat(500);

            if amount <= fee {
                println!("UTXO amount is too small to cover the miner fee.");
                return;
            }

            let psbt_base64 = tx::create_refresh_psbt(outpoint, amount, &script, &address, fee);

            println!("========================================");
            println!("PSBT GENERATED SUCCESSFULLY");
            println!("========================================");
            println!("Transfer this Base64 string to your Hardware Wallet to sign offline:");
            println!("\n{}\n", psbt_base64);
            println!(
                "Once signed, you can broadcast the final transaction using any Bitcoin node."
            );
        }

        Commands::Recover {
            backup_key,
            primary_pubkey,
            delay_blocks,
            destination,
        } => {
            println!("Attempting dead-man's switch recovery...");

            let password = rpassword::prompt_password("Enter Backup Recovery Password: ").unwrap();
            let decrypted_hex = match keystore::decrypt_key(backup_key, &password) {
                Ok(k) => k,
                Err(e) => {
                    println!("{}", e);
                    return;
                }
            };

            let backup_sec =
                SecretKey::from_str(&decrypted_hex).expect("Corrupted backup key payload");
            // ------------------------------

            let primary_pub =
                bitcoin::PublicKey::from_str(primary_pubkey).expect("Invalid primary pubkey");

            let dest_address = Address::from_str(destination)
                .expect("Invalid destination address")
                .require_network(network)
                .expect("Destination address is not on the correct network");

            let secp = secp256k1::Secp256k1::new();
            let backup_raw_pub = secp256k1::PublicKey::from_secret_key(&secp, &backup_sec);
            let backup_pub = bitcoin::PublicKey::new(backup_raw_pub);

            let script =
                scripting::build_vault_script(&primary_pub, &backup_pub, *delay_blocks as i64);
            let vault_address = scripting::generate_vault_address(&script, network);

            println!("Target Vault Address: {}", vault_address);

            let current_height = match client.get_block_tip_height() {
                Ok(h) => h,
                Err(e) => {
                    println!("Failed to fetch current block height: {}", e);
                    return;
                }
            };

            let utxos = match client.get_utxos(&vault_address.to_string()) {
                Ok(u) => u,
                Err(e) => {
                    println!("Failed to fetch UTXOs: {}", e);
                    return;
                }
            };

            if utxos.is_empty() {
                println!("No funds found in the vault.");
                return;
            }

            let utxo = &utxos[0];

            if !utxo.status.confirmed {
                println!("FAIL: UTXO is unconfirmed! The time-lock countdown hasn't even started.");
                return;
            }

            let utxo_height = utxo.status.block_height.unwrap();
            let blocks_passed = current_height.saturating_sub(utxo_height);

            println!("Blocks Elapsed: {} / {}", blocks_passed, delay_blocks);

            if blocks_passed < *delay_blocks as u32 {
                let remaining = *delay_blocks as u32 - blocks_passed;
                println!(
                    "ACCESS DENIED: Time-lock active. You must wait {} more blocks.",
                    remaining
                );
                return;
            }

            println!("Time-lock expired. Proceeding with recovery sweep...");

            let outpoint = OutPoint::from_str(&format!("{}:{}", utxo.txid, utxo.vout)).unwrap();
            let amount = Amount::from_sat(utxo.value);
            let fee = Amount::from_sat(500);

            if amount <= fee {
                println!("Amount too small to cover the miner fee.");
                return;
            }

            let tx = tx::create_recovery_tx(
                outpoint,
                amount,
                &script,
                &dest_address,
                &backup_sec,
                *delay_blocks,
                fee,
            );
            let tx_hex = hex::encode(bitcoin::consensus::encode::serialize(&tx));

            println!("Broadcasting Recovery Transaction...");
            match client.broadcast_tx(&tx_hex) {
                Ok(txid) => println!("Success! Funds swept safely. TXID: {}", txid),
                Err(e) => println!("Broadcast failed: {}", e),
            }
        }

        Commands::Daemon {
            vault_address,
            delay_blocks,
            alert_threshold,
            poll_interval,
        } => {
            let daemon = daemon::VaultDaemon::new(
                &client,
                vault_address.clone(),
                *delay_blocks as u32,
                *alert_threshold,
                *poll_interval,
            );

            // This will block the main thread forever
            daemon.run_forever();
        }
    }
}
