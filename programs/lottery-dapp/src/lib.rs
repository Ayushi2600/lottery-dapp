
use anchor_lang::prelude::*;
use anchor_lang::solana_program::{
    system_instruction,
    program::invoke,
    clock::Clock,
    hash::hash,
};
use std::mem::size_of;

declare_id!("3Lx1QeSxSs7wfwwHjPXuNRGUTzB3mYyP1SJKpY4iH5Un");

#[program]
pub mod lottery_dapp {
    use super::*;

    pub fn create_lottery(ctx: Context<CreateLottery>) -> Result<()> {
        let lottery = &mut ctx.accounts.lottery;
        lottery.authority = *ctx.accounts.authority.key;
        lottery.is_active = true;
        lottery.winning_ticket_id = None;
        lottery.total_prize = 0;
        lottery.last_ticket_id = 0;
        lottery.participants = Vec::new();
        Ok(())
    }

    pub fn buy_ticket(ctx: Context<BuyTicket>, lottery_number: u32) -> Result<()> {
        let lottery = &mut ctx.accounts.lottery;
        let ticket = &mut ctx.accounts.ticket;
        let user = &ctx.accounts.user;

        require!(lottery.is_active, ErrorCode::LotteryNotActive);
        require!(lottery_number >= 1 && lottery_number <= 500, ErrorCode::InvalidLotteryNumber);

        let ticket_price: u64 = 1_000_000_000; // 1 SOL

        invoke(
            &system_instruction::transfer(user.key, &lottery.key(), ticket_price),
            &[
                user.to_account_info(),
                lottery.to_account_info(),
                ctx.accounts.system_program.to_account_info(),
            ],
        )?;

        lottery.total_prize = lottery.total_prize.checked_add(ticket_price).ok_or(ErrorCode::Overflow)?;

        ticket.id = lottery.last_ticket_id;
        ticket.lottery = lottery.key();
        ticket.lottery_number = lottery_number;
        ticket.user = *user.key;
        ticket.claimed = false;

        if !lottery.participants.contains(user.key) {
            lottery.participants.push(*user.key);
        }

        lottery.last_ticket_id = lottery.last_ticket_id.checked_add(1).ok_or(ErrorCode::Overflow)?;

        msg!("Ticket bought: {}, Number: {}, Ticket ID: {}", ticket.user, ticket.lottery_number, ticket.id);

        Ok(())
    }

    pub fn pick_winner(ctx: Context<PickWinner>) -> Result<()> {
        let lottery = &mut ctx.accounts.lottery;

        require_keys_eq!(ctx.accounts.authority.key(), lottery.authority, ErrorCode::Unauthorized);
        require!(lottery.is_active, ErrorCode::LotteryNotActive);
        require!(lottery.winning_ticket_id.is_none(), ErrorCode::WinnerAlreadySelected);
        require!(lottery.last_ticket_id > 0, ErrorCode::NoParticipants);

        let clock = Clock::get()?;
        let slot_hash = hash(&clock.slot.to_le_bytes());
        let hash_bytes = slot_hash.as_ref();
        let winning_index = (u64::from_le_bytes(
            hash_bytes[0..8].try_into().map_err(|_| ErrorCode::HashingError)?
        ) % lottery.last_ticket_id as u64) as u32;

        lottery.winning_ticket_id = Some(winning_index);
        lottery.is_active = false;

        msg!("Winning Ticket ID selected: {}", winning_index);
        msg!("Participants:");
        for participant in lottery.participants.iter() {
            msg!("- {}", participant);
        }

        Ok(())
    }

    pub fn claim_prize(ctx: Context<ClaimPrize>) -> Result<()> {
        let lottery = &mut ctx.accounts.lottery;
        let ticket = &mut ctx.accounts.ticket;
        let user = &ctx.accounts.user;

        let winning_ticket_id = lottery.winning_ticket_id.ok_or(ErrorCode::NoWinnerSelected)?;

        require!(ticket.id == winning_ticket_id, ErrorCode::NotWinner);
        require!(lottery.total_prize > 0, ErrorCode::PrizePoolEmpty);

        let prize_amount = lottery.total_prize;
        let lottery_lamports = **lottery.to_account_info().try_borrow_lamports()?;
        require!(lottery_lamports >= prize_amount, ErrorCode::InsufficientLotteryBalance);

        **lottery.to_account_info().try_borrow_mut_lamports()? = lottery_lamports.checked_sub(prize_amount).ok_or(ErrorCode::Overflow)?;
        **user.to_account_info().try_borrow_mut_lamports()? = user.to_account_info().lamports().checked_add(prize_amount).ok_or(ErrorCode::Overflow)?;

        ticket.claimed = true;
        lottery.total_prize = 0;

        msg!("Prize claimed! Winner Address: {}, Amount: {} lamports, Winning Ticket ID: {}, Winner's Chosen Number: {}",
            user.key(), prize_amount, winning_ticket_id, ticket.lottery_number);

        msg!("Ticket Owner: {}", ticket.user);
        msg!("Signer: {}", user.key());

        Ok(())
    }
}

#[derive(Accounts)]
pub struct CreateLottery<'info> {
    #[account(
        init,
        payer = authority,
        space = 8 + size_of::<Lottery>() + (32 * 100),
        seeds = [b"lottery", authority.key().as_ref()],
        bump
    )]
    pub lottery: Account<'info, Lottery>,
    #[account(mut)]
    pub authority: Signer<'info>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
#[instruction(lottery_number: u32)]
pub struct BuyTicket<'info> {
    #[account(mut)]
    pub lottery: Account<'info, Lottery>,
    #[account(
        init,
        payer = user,
        space = 8 + size_of::<Ticket>(),
        seeds = [
            b"ticket",
            lottery.key().as_ref(),
            &lottery.last_ticket_id.to_le_bytes()
        ],
        bump
    )]
    pub ticket: Account<'info, Ticket>,
    #[account(mut)]
    pub user: Signer<'info>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct PickWinner<'info> {
    #[account(mut, has_one = authority)]
    pub lottery: Account<'info, Lottery>,
    pub authority: Signer<'info>,
}

#[derive(Accounts)]
pub struct ClaimPrize<'info> {
    #[account(mut)]
    pub lottery: Account<'info, Lottery>,
    #[account(
        mut,
        constraint = ticket.lottery == lottery.key() @ ErrorCode::LotteryMismatch,
        constraint = !ticket.claimed @ ErrorCode::PrizeAlreadyClaimed,
        has_one = user @ ErrorCode::TicketUserMismatch
    )]
    pub ticket: Account<'info, Ticket>,
    #[account(mut)]
    pub user: Signer<'info>,
}

#[account]
pub struct Lottery {
    pub authority: Pubkey,
    pub is_active: bool,
    pub winning_ticket_id: Option<u32>,
    pub total_prize: u64,
    pub last_ticket_id: u32,
    pub participants: Vec<Pubkey>,
}

#[account]
pub struct Ticket {
    pub id: u32,
    pub lottery: Pubkey,
    pub lottery_number: u32,
    pub user: Pubkey,
    pub claimed: bool,
}

#[error_code]
pub enum ErrorCode {
    #[msg("The lottery is not active.")]
    LotteryNotActive,
    #[msg("Invalid lottery number. Choose between 1 and 500.")]
    InvalidLotteryNumber,
    #[msg("Math overflow occurred.")]
    Overflow,
    #[msg("Unauthorized access.")]
    Unauthorized,
    #[msg("Winner already selected.")]
    WinnerAlreadySelected,
    #[msg("No participants in the lottery.")]
    NoParticipants,
    #[msg("Hashing error occurred.")]
    HashingError,
    #[msg("User already participated in the lottery.")]
    AlreadyParticipated,
    #[msg("No winner has been selected yet.")]
    NoWinnerSelected,
    #[msg("You are not the winner.")]
    NotWinner,
    #[msg("Prize pool is empty.")]
    PrizePoolEmpty,
    #[msg("Insufficient lamports in the lottery account.")]
    InsufficientLotteryBalance,
    #[msg("Ticket already claimed.")]
    PrizeAlreadyClaimed,
    #[msg("Ticket does not belong to this lottery.")]
    LotteryMismatch,
    #[msg("This ticket does not belong to the signer.")]
    TicketUserMismatch,
}
