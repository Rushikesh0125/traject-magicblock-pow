//! MagicBlock Ephemeral SPL Token plumbing: the bank's token account is mirrored into the ER through an "ephemeral
//! ATA" (eATA) that the Ephemeral SPL Token program creates and delegates. Adapted from MagicBlock's binary-prediction
//! example (github.com/magicblock-labs/magicblock-engine-examples, MIT licence, © 2024 MagicBlock Pte. Ltd.).
use anchor_lang::prelude::*;
use anchor_lang::solana_program::{
    instruction::{AccountMeta, Instruction},
    program::invoke,
};

pub const EPHEMERAL_SPL_TOKEN_PROGRAM_ID: Pubkey = pubkey!("SPLxh1LVZzEkX99H6rqYizhytLWPZVV296zyYDPagv2");
pub const DELEGATION_PROGRAM_ID: Pubkey = pubkey!("DELeGGvXpWV2fqJUhqcF5ZSYMS4JTLjteaAMARRSaeSh");
pub const ASSOCIATED_TOKEN_PROGRAM_ID: Pubkey = pubkey!("ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL");
pub const TOKEN_PROGRAM_ID: Pubkey = anchor_spl::token::ID;

pub fn ephemeral_ata_pda(owner: &Pubkey, mint: &Pubkey) -> Pubkey {
    Pubkey::find_program_address(&[owner.as_ref(), mint.as_ref()], &EPHEMERAL_SPL_TOKEN_PROGRAM_ID).0
}
pub fn vault_pda(mint: &Pubkey) -> Pubkey {
    Pubkey::find_program_address(&[mint.as_ref()], &EPHEMERAL_SPL_TOKEN_PROGRAM_ID).0
}
pub fn associated_token_pda(owner: &Pubkey, mint: &Pubkey) -> Pubkey {
    Pubkey::find_program_address(
        &[owner.as_ref(), TOKEN_PROGRAM_ID.as_ref(), mint.as_ref()],
        &ASSOCIATED_TOKEN_PROGRAM_ID,
    )
    .0
}
pub fn eata_buffer_pda(delegated: &Pubkey) -> Pubkey {
    Pubkey::find_program_address(&[b"buffer", delegated.as_ref()], &EPHEMERAL_SPL_TOKEN_PROGRAM_ID).0
}
pub fn record_pda(delegated: &Pubkey) -> Pubkey {
    Pubkey::find_program_address(&[b"delegation", delegated.as_ref()], &DELEGATION_PROGRAM_ID).0
}
pub fn metadata_pda(delegated: &Pubkey) -> Pubkey {
    Pubkey::find_program_address(&[b"delegation-metadata", delegated.as_ref()], &DELEGATION_PROGRAM_ID).0
}

/// InitializeEphemeralAta (0): the eATA for `owner` and `mint`.
pub fn init_ephemeral_ata<'info>(
    program: &AccountInfo<'info>,
    eata: &AccountInfo<'info>,
    owner: &AccountInfo<'info>,
    mint: &AccountInfo<'info>,
    payer: &AccountInfo<'info>,
    system_program: &AccountInfo<'info>,
) -> Result<()> {
    let ix = Instruction {
        program_id: EPHEMERAL_SPL_TOKEN_PROGRAM_ID,
        accounts: vec![
            AccountMeta::new(eata.key(), false),
            AccountMeta::new(payer.key(), true),
            AccountMeta::new_readonly(owner.key(), false),
            AccountMeta::new_readonly(mint.key(), false),
            AccountMeta::new_readonly(system_program.key(), false),
        ],
        data: vec![0],
    };
    invoke(&ix, &[eata.clone(), payer.clone(), owner.clone(), mint.clone(), system_program.clone(), program.clone()])?;
    Ok(())
}

/// InitializeGlobalVault (1): the per-mint vault that backs every eATA. Skipped when it already exists.
#[allow(clippy::too_many_arguments)]
pub fn init_vault<'info>(
    program: &AccountInfo<'info>,
    vault: &AccountInfo<'info>,
    mint: &AccountInfo<'info>,
    payer: &AccountInfo<'info>,
    vault_eata: &AccountInfo<'info>,
    vault_ata: &AccountInfo<'info>,
    token_program: &AccountInfo<'info>,
    associated_token_program: &AccountInfo<'info>,
    system_program: &AccountInfo<'info>,
) -> Result<()> {
    if vault.lamports() > 0 {
        return Ok(());
    }
    let ix = Instruction {
        program_id: EPHEMERAL_SPL_TOKEN_PROGRAM_ID,
        accounts: vec![
            AccountMeta::new(vault.key(), false),
            AccountMeta::new(payer.key(), true),
            AccountMeta::new_readonly(mint.key(), false),
            AccountMeta::new(vault_eata.key(), false),
            AccountMeta::new(vault_ata.key(), false),
            AccountMeta::new_readonly(token_program.key(), false),
            AccountMeta::new_readonly(associated_token_program.key(), false),
            AccountMeta::new_readonly(system_program.key(), false),
        ],
        data: vec![1],
    };
    invoke(
        &ix,
        &[
            vault.clone(),
            payer.clone(),
            mint.clone(),
            vault_eata.clone(),
            vault_ata.clone(),
            token_program.clone(),
            associated_token_program.clone(),
            system_program.clone(),
            program.clone(),
        ],
    )?;
    Ok(())
}

/// DelegateEphemeralAta (4): moves an eATA to the ER, pinned to `validator` when given.
#[allow(clippy::too_many_arguments)]
pub fn delegate_ephemeral_ata<'info>(
    program: &AccountInfo<'info>,
    payer: &AccountInfo<'info>,
    eata: &AccountInfo<'info>,
    buffer: &AccountInfo<'info>,
    record: &AccountInfo<'info>,
    metadata: &AccountInfo<'info>,
    delegation_program: &AccountInfo<'info>,
    system_program: &AccountInfo<'info>,
    validator: Option<Pubkey>,
) -> Result<()> {
    let mut data = vec![4];
    if let Some(v) = validator {
        data.extend_from_slice(v.as_ref());
    }
    let ix = Instruction {
        program_id: EPHEMERAL_SPL_TOKEN_PROGRAM_ID,
        accounts: vec![
            AccountMeta::new(payer.key(), true),
            AccountMeta::new(eata.key(), false),
            AccountMeta::new_readonly(EPHEMERAL_SPL_TOKEN_PROGRAM_ID, false),
            AccountMeta::new(buffer.key(), false),
            AccountMeta::new(record.key(), false),
            AccountMeta::new(metadata.key(), false),
            AccountMeta::new_readonly(delegation_program.key(), false),
            AccountMeta::new_readonly(system_program.key(), false),
        ],
        data,
    };
    invoke(
        &ix,
        &[
            payer.clone(),
            eata.clone(),
            program.clone(),
            buffer.clone(),
            record.clone(),
            metadata.clone(),
            delegation_program.clone(),
            system_program.clone(),
        ],
    )?;
    Ok(())
}
