use bitcoin::hashes::Hash;
use bitcoin::psbt::{Input as PsbtInput, Output as PsbtOutput, Psbt};
use bitcoin::secp256k1::{Message, Secp256k1, SecretKey};
use bitcoin::sighash::{EcdsaSighashType, SighashCache};
use bitcoin::{
    Address, Amount, OutPoint, ScriptBuf, Sequence, Transaction, TxIn, TxOut, Witness,
    absolute::LockTime,
};

/// Helper to create a signed transaction spending from our P2WSH vault.
fn sign_vault_tx(
    mut tx: Transaction,
    input_index: usize,
    vault_script: &ScriptBuf,
    prev_amount: Amount,
    secret_key: &SecretKey,
    is_primary_path: bool,
) -> Transaction {
    let secp = Secp256k1::new();

    // 1. Calculate the signature hash (BIP143 for SegWit)
    let mut sighash_cache = SighashCache::new(&tx);
    let sighash_type = EcdsaSighashType::All;
    let sighash = sighash_cache
        .p2wsh_signature_hash(input_index, vault_script, prev_amount, sighash_type)
        .expect("Failed to compute sighash");

    // 2. Sign the hash with ECDSA
    let message = Message::from_digest(sighash.to_byte_array());
    let signature = secp.sign_ecdsa(&message, secret_key);

    // 3. Serialize the signature with the sighash flag appended (Bitcoin standard)
    let mut sig_with_hash = signature.serialize_der().to_vec();
    sig_with_hash.push(sighash_type as u8);

    // 4. Construct the Witness stack based on our script's OP_IF/OP_ELSE
    let mut witness = Witness::new();
    witness.push(sig_with_hash); // The signature

    if is_primary_path {
        // Path A requires a '1' (or any non-zero value) to trigger OP_IF
        witness.push(vec![1]);
    } else {
        // Path B requires an empty vector (evaluates to false/0) to trigger OP_ELSE
        witness.push(vec![]);
    }

    // Always push the redeem script as the last item in a P2WSH witness
    witness.push(vault_script.as_bytes());

    // 5. Inject the witness into the transaction input
    tx.input[input_index].witness = witness;
    tx
}

/// Creates a transaction for the Backup Owner to sweep the funds.
pub fn create_recovery_tx(
    utxo_outpoint: OutPoint,
    utxo_amount: Amount,
    vault_script: &ScriptBuf,
    destination_address: &Address,
    backup_secret: &SecretKey,
    relative_lock_blocks: u16,
    fee: Amount,
) -> Transaction {
    // CRITICAL: We MUST set the nSequence of the input to match or exceed the OP_CHECKSEQUENCEVERIFY value in our script.
    let sequence = Sequence::from_height(relative_lock_blocks);

    let unsigned_tx = Transaction {
        version: bitcoin::transaction::Version::TWO,
        lock_time: LockTime::ZERO,
        input: vec![TxIn {
            previous_output: utxo_outpoint,
            script_sig: ScriptBuf::new(),
            sequence,
            witness: Witness::new(),
        }],
        output: vec![TxOut {
            value: utxo_amount - fee,
            script_pubkey: destination_address.script_pubkey(),
        }],
    };

    sign_vault_tx(
        unsigned_tx,
        0,
        vault_script,
        utxo_amount,
        backup_secret,
        false,
    )
}

/// Creates an unsigned PSBT for offline hardware wallet signing
pub fn create_refresh_psbt(
    utxo_outpoint: OutPoint,
    utxo_amount: Amount,
    vault_script: &ScriptBuf,
    vault_address: &Address,
    fee: Amount,
) -> String {
    // 1. Build the raw unsigned transaction
    let unsigned_tx = Transaction {
        version: bitcoin::transaction::Version::TWO,
        lock_time: LockTime::ZERO,
        input: vec![TxIn {
            previous_output: utxo_outpoint,
            script_sig: ScriptBuf::new(),
            sequence: Sequence::from_consensus(0xFFFFFFFD), // RBF enabled
            witness: Witness::new(),
        }],
        output: vec![TxOut {
            value: utxo_amount - fee,
            script_pubkey: vault_address.script_pubkey(),
        }],
    };

    // 2. Wrap it in a PSBT structure
    let mut psbt = Psbt::from_unsigned_tx(unsigned_tx).expect("Failed to create PSBT");

    // 3. Hardware wallets are blind. We MUST provide the UTXO amount and the Witness Script
    // so the hardware wallet knows exactly what it is signing and can verify the fee.
    let mut psbt_input = PsbtInput::default();
    psbt_input.witness_utxo = Some(TxOut {
        value: utxo_amount,
        script_pubkey: vault_address.script_pubkey(),
    });
    psbt_input.witness_script = Some(vault_script.clone());

    psbt.inputs = vec![psbt_input];
    psbt.outputs = vec![PsbtOutput::default()];

    // 4. Encode to Base64 (Standard format for SD cards and QR codes)
    use base64::{Engine as _, engine::general_purpose};
    general_purpose::STANDARD.encode(psbt.serialize())
}
