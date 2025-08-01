use anchor_lang::prelude::*;
use anchor_lang::system_program::{transfer, Transfer};
use anchor_spl::{
    associated_token::AssociatedToken,
    token_interface::{
        Mint, TokenAccount, TokenInterface, TransferChecked, transfer_checked, CloseAccount, close_account,
    },
    metadata::{MasterEditionAccount, Metadata, MetadataAccount},
};

declare_id!("CfcoUQwn2VQvk3hvvcbihNG76qXNitLESStbkyfyCDZE");

// ========== Constants ==========
#[constant]
pub const SEED: &str = "anchor";

// ========== Errors ==========
#[error_code]
pub enum MarketplaceError {
    #[msg("Name cannot be undefined")]
    UndefinedName,
    #[msg("Name cannot be longer than 32 characters")]
    NameTooLong,
    #[msg("Error while performing arithmetic probable overflow")]
    MathOverflowError,
}

// ========== State ==========
#[account]
pub struct Marketplace {
    pub admin: Pubkey,
    pub name: String,
    pub fee_bps: u16,
    pub treasury_bump: u8,
    pub rewards_bump: u8,
    pub bump: u8,
}

impl Marketplace {
    pub const INIT_SPACE: usize = 32 + 2 + 1 + 1 + 1 + 4 + 32; // admin, fee_bps, bumps, name (max 32)
}

#[account]
pub struct Listing {
    pub seller: Pubkey,
    pub mint: Pubkey,
    pub price: u64,
    pub bump: u8,
    pub is_active: bool,
}

impl Listing {
    pub const INIT_SPACE: usize = 32 + 32 + 8 + 1 + 1;
}

// ========== Parameters ==========
#[derive(AnchorDeserialize, AnchorSerialize, PartialEq)]
pub struct InitializeParams {
    pub name: String,
    pub fee_bps: u16,
}

#[derive(AnchorDeserialize, AnchorSerialize, PartialEq)]
pub struct InitializListingeParams {
    pub price: u64,
}

// ========== Instruction Contexts ==========

#[derive(Accounts)]
#[instruction(name: String)]
pub struct InitializeMarketplace<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,

    #[account(
        mut,
        seeds = [b"treasury", marketplace.key().as_ref()],
        bump
    )]
    pub treasury: SystemAccount<'info>,

    #[account(
        init,
        payer = admin,
        seeds = [b"marketplace", name.as_bytes()],
        bump,
        space = 8 + Marketplace::INIT_SPACE
    )]
    pub marketplace: Account<'info, Marketplace>,

    #[account(
        init,
        payer = admin,
        mint::decimals = 6,
        mint::authority = marketplace,
        seeds = [b"rewards", marketplace.key().as_ref()],
        bump
    )]
    pub reward_mint: InterfaceAccount<'info, Mint>,

    pub system_program: Program<'info, System>,
    pub token_program: Interface<'info, TokenInterface>,
}

impl<'info> InitializeMarketplace<'info> {
    pub fn handle(&mut self, name: String, fee_bps: u16, bumps: &InitializeMarketplaceBumps) -> Result<()> {
        require!(name.len() < 4 + 32, MarketplaceError::NameTooLong);
        require!(name.len() > 0, MarketplaceError::UndefinedName);
        self.marketplace.set_inner(Marketplace {
            admin: self.admin.key(),
            treasury_bump: bumps.treasury,
            rewards_bump: bumps.reward_mint,
            bump: bumps.marketplace,
            fee_bps,
            name,
        });
        Ok(())
    }
}

#[derive(Accounts)]
pub struct ListNFT<'info> {
    #[account(mut)]
    pub seller: Signer<'info>,
    pub mint: InterfaceAccount<'info, Mint>,
    pub collection_mint: InterfaceAccount<'info, Mint>,

    #[account(
        init_if_needed,
        payer = seller,
        associated_token::mint = mint,
        associated_token::authority = seller,
        associated_token::token_program = token_program
    )]
    pub seller_ata: InterfaceAccount<'info, TokenAccount>,

    #[account(
        seeds = [b"marketplace", marketplace.name.as_bytes()],
        bump = marketplace.bump,
    )]
    pub marketplace: Account<'info, Marketplace>,

    #[account(
        init,
        payer = seller,
        seeds = [b"listing", marketplace.key().as_ref(), mint.key().as_ref()],
        bump,
        space = 8 + Listing::INIT_SPACE
    )]
    pub listing: Account<'info, Listing>,

    #[account(
        init_if_needed,
        payer = seller,
        associated_token::authority = listing,
        associated_token::mint = mint,
        associated_token::token_program = token_program
    )]
    pub listing_ata: InterfaceAccount<'info, TokenAccount>,

    #[account(
        seeds = [
            b"metadata",
            metadata_program.key().as_ref(),
            mint.key().as_ref(),
        ],
        bump,
        seeds::program = metadata_program.key(),
        constraint = metadata.collection.as_ref().unwrap().key.as_ref() == collection_mint.key().as_ref(),
        constraint = metadata.mint.key() == mint.key(),
    )]
    pub metadata: Account<'info, MetadataAccount>,

    #[account(
        seeds = [
            b"metadata",
            metadata_program.key().as_ref(),
            mint.key().as_ref(),
            b"edition"
        ],
        seeds::program = metadata_program.key(),
        bump
    )]
    pub edition: Account<'info, MasterEditionAccount>,

    pub metadata_program: Program<'info, Metadata>,
    pub system_program: Program<'info, System>,
    pub token_program: Interface<'info, TokenInterface>,
    pub associated_token_program: Program<'info, AssociatedToken>,
}

impl<'info> ListNFT<'info> {
    pub fn initialize_listing(&mut self, price: u64, bumps: &ListNFTBumps) -> Result<()> {
        self.listing.set_inner(Listing {
            seller: self.seller.key(),
            mint: self.mint.key(),
            price,
            bump: bumps.listing,
            is_active: true,
        });
        Ok(())
    }

    pub fn list_nft(&mut self) -> Result<()> {
        let cpi_accounts = TransferChecked {
            authority: self.seller.to_account_info(),
            from: self.seller_ata.to_account_info(),
            mint: self.mint.to_account_info(),
            to: self.listing_ata.to_account_info(),
        };

        let cpi_ctx = CpiContext::new(self.token_program.to_account_info(), cpi_accounts);
        transfer_checked(cpi_ctx, 1, self.mint.decimals)?;
        Ok(())
    }
}

#[derive(Accounts)]
pub struct Purchase<'info> {
    #[account(mut)]
    pub buyer: Signer<'info>,
    #[account(mut)]
    pub seller: SystemAccount<'info>,

    pub mint: InterfaceAccount<'info, Mint>,
    pub collection_mint: InterfaceAccount<'info, Mint>,

    #[account(
        init_if_needed,
        payer = buyer,
        associated_token::mint = mint,
        associated_token::authority = buyer,
        associated_token::token_program = token_program
    )]
    pub buyer_ata: InterfaceAccount<'info, TokenAccount>,

    #[account(
        mut,
        associated_token::mint = mint,
        associated_token::authority = seller,
        associated_token::token_program = token_program
    )]
    pub seller_ata: InterfaceAccount<'info, TokenAccount>,

    #[account(
        mut,
        associated_token::mint = mint,
        associated_token::authority = listing,
        associated_token::token_program = token_program
    )]
    pub listing_ata: InterfaceAccount<'info, TokenAccount>,

    #[account(
        mut,
        seeds = [b"listing", marketplace.key().as_ref(), mint.key().as_ref()],
        bump = listing.bump,
        close = seller
    )]
    pub listing: Account<'info, Listing>,

    #[account(
        seeds = [b"marketplace", marketplace.name.as_bytes()],
        bump = marketplace.bump,
    )]
    pub marketplace: Account<'info, Marketplace>,

    #[account(
        seeds = [
            b"metadata",
            metadata_program.key().as_ref(),
            mint.key().as_ref(),
        ],
        seeds::program = metadata_program.key(),
        bump,
        constraint = metadata.collection.as_ref().unwrap().key.as_ref() == collection_mint.key().as_ref(),
        constraint = metadata.mint.key() == mint.key(),
    )]
    pub metadata: Account<'info, MetadataAccount>,

    #[account(
        seeds = [
            b"metadata",
            metadata_program.key().as_ref(),
            mint.key().as_ref(),
            b"edition"
        ],
        seeds::program = metadata_program.key(),
        bump
    )]
    pub edition: Account<'info, MasterEditionAccount>,

    #[account(
        mut,
        seeds = [b"treasury", marketplace.key().as_ref()],
        bump = marketplace.treasury_bump,
    )]
    pub treasury: SystemAccount<'info>,

    pub metadata_program: Program<'info, Metadata>,
    pub system_program: Program<'info, System>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub token_program: Interface<'info, TokenInterface>,
}

impl<'info> Purchase<'info> {
    pub fn make_payment(&mut self) -> Result<()> {
        let token_price = self.listing.price;
        let marketplace_fee = self.marketplace.fee_bps as u64;

        let amount_to_transfer_as_fee = token_price
            .checked_mul(marketplace_fee)
            .and_then(|mul_result| mul_result.checked_div(10_000))
            .ok_or_else(|| error!(MarketplaceError::MathOverflowError));

        let amount_to_transfer_to_seller =
            token_price.checked_sub(*amount_to_transfer_as_fee.as_ref().unwrap());

        let cpi_account_fee_ix = Transfer {
            from: self.buyer.to_account_info(),
            to: self.treasury.to_account_info(),
        };

        let cpi_account_amount_seller_ix = Transfer {
            from: self.buyer.to_account_info(),
            to: self.seller.to_account_info(),
        };

        transfer(
            CpiContext::new(self.system_program.to_account_info(), cpi_account_fee_ix),
            amount_to_transfer_as_fee.unwrap(),
        )?;
        transfer(
            CpiContext::new(
                self.system_program.to_account_info(),
                cpi_account_amount_seller_ix,
            ),
            amount_to_transfer_to_seller.unwrap(),
        )?;

        Ok(())
    }

    pub fn transfer_nft(&mut self) -> Result<()> {
        let cpi_accounts_to_transfer_nft = TransferChecked {
            authority: self.listing.to_account_info(),
            from: self.listing_ata.to_account_info(),
            to: self.buyer_ata.to_account_info(),
            mint: self.mint.to_account_info(),
        };

        let signer_seeds: &[&[&[u8]]] = &[&[
            b"listing",
            &self.marketplace.key().to_bytes(),
            &self.mint.key().to_bytes(),
            &[self.listing.bump],
        ]];

        let cpi_context = CpiContext::new_with_signer(
            self.token_program.to_account_info(),
            cpi_accounts_to_transfer_nft,
            signer_seeds,
        );

        transfer_checked(cpi_context, 1, self.mint.decimals)?;

        let cpi_close_accounts = CloseAccount {
            account: self.listing_ata.to_account_info(),
            authority: self.listing.to_account_info(),
            destination: self.buyer.to_account_info(),
        };

        let cpi_close_context = CpiContext::new_with_signer(
            self.token_program.to_account_info(),
            cpi_close_accounts,
            signer_seeds,
        );
        close_account(cpi_close_context)?;

        Ok(())
    }
}

// ========== Main Program Entrypoints ==========

#[program]
pub mod anchor_marketplace {
    use super::*;

    pub fn initialize(ctx: Context<InitializeMarketplace>, params: InitializeParams) -> Result<()> {
        ctx.accounts.handle(params.name, params.fee_bps, &ctx.bumps)?;
        Ok(())
    }

    pub fn list_nft(ctx: Context<ListNFT>, params: InitializListingeParams) -> Result<()> {
        ctx.accounts.initialize_listing(params.price, &ctx.bumps)?;
        ctx.accounts.list_nft()?;
        Ok(())
    }

    pub fn purchase_nft(ctx: Context<Purchase>) -> Result<()> {
        ctx.accounts.make_payment()?;
        ctx.accounts.transfer_nft()?;
        Ok(())
    }
}