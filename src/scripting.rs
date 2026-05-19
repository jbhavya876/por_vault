use bitcoin::opcodes::all::*;
use bitcoin::script::Builder;
use bitcoin::{Address, Network, PublicKey, ScriptBuf};

/// Constructs the bare Bitcoin script for the inheritance vault.
pub fn build_vault_script(
    primary_key: &PublicKey,
    backup_key: &PublicKey,
    relative_lock_blocks: i64,
) -> ScriptBuf {
    Builder::new()
        .push_opcode(OP_IF)
        // PATH A: Primary Owner (Alive & Active)
        // Expects stack: [Primary_Signature, 1]
        .push_key(primary_key)
        .push_opcode(OP_CHECKSIG)
        .push_opcode(OP_ELSE)
        // PATH B: Backup Owner (Dead Man's Switch triggered)
        // Expects stack: [Backup_Signature, 0]
        .push_int(relative_lock_blocks)
        .push_opcode(OP_CSV)
        .push_opcode(OP_DROP)
        .push_key(backup_key)
        .push_opcode(OP_CHECKSIG)
        .push_opcode(OP_ENDIF)
        .into_script()
}

/// Wraps our custom script into a standard Pay-to-Witness-Script-Hash (P2WSH) address.
/// This is the address we will actually send funds to.
pub fn generate_vault_address(vault_script: &ScriptBuf, network: Network) -> Address {
    Address::p2wsh(vault_script, network)
}
