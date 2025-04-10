use anchor_lang::prelude::*;
use anchor_lang::solana_program::{
    clock::Clock,
    system_instruction,
    program::invoke,
    sysvar::Sysvar,
    hash::hash
};
use std::mem::size_of;
use std::convert::TryInto; 

declare_id!("3Lx1QeSxSs7wfwwHjPXuNRGUTzB3mYyP1SJKpY4iH5Un");

#[program]
pub mod lottery_dapp {
    use super::*;

    pub fn create_lottery(ctx: Context<CreateLottery>, ticket_price: u64) -> Result<()> {

        let lottery = &mut ctx.accounts.lottery;
        lottery.authority = *ctx.accounts.authority.key;
        lottery.ticket_price = ticket_price;
        lottery.is_active = true;
        lottery.winning_ticket_id = None;
        lottery.total_prize = 0;
        lottery.last_ticket_id = 0;
        lottery.participants = Vec::new();
        Ok(())
    }

    // Allow users to buy a ticket with a chosen number
    pub fn buy_ticket(ctx: Context<BuyTicket>, lottery_number: u32) -> Result<()> {
        let lottery = &mut ctx.accounts.lottery;
        let ticket = &mut ctx.accounts.ticket;
        let user = &ctx.accounts.user;

        if !lottery.is_active {
            return Err(ErrorCode::LotteryNotActive.into());
        }
        if lottery_number == 0 || lottery_number > 10000 {
            return Err(ErrorCode::InvalidLotteryNumber.into());
        }

        let transfer_ix = system_instruction::transfer(
            user.key,
            &lottery.key(),
            lottery.ticket_price,
        );
        invoke(
            &transfer_ix,
            &[
                user.to_account_info(),
                lottery.to_account_info(),
                ctx.accounts.system_program.to_account_info(),
            ],
        )?;

        lottery.total_prize = lottery.ticket_price.checked_add(lottery.total_prize)
            .ok_or(ErrorCode::Overflow)?;

        ticket.id = lottery.last_ticket_id;
        ticket.lottery = lottery.key();
        ticket.lottery_number = lottery_number;
        ticket.user = *user.key;
        ticket.claimed = false;

        if !lottery.participants.contains(user.key) {
            lottery.participants.push(*user.key);
        }

        lottery.last_ticket_id = lottery.last_ticket_id.checked_add(1)
             .ok_or(ErrorCode::Overflow)?;

        msg!("Ticket purchased - User: {}, Ticket ID: {}, Chosen Number: {}",
            ticket.user, ticket.id, lottery_number);
        Ok(())
    }

    // Authority picks a winning ticket ID based on slot hash
    pub fn pick_winner(ctx: Context<PickWinner>) -> Result<()> {
        let lottery = &mut ctx.accounts.lottery;

        if ctx.accounts.authority.key() != lottery.authority {
            return Err(ErrorCode::Unauthorized.into());
        }
        if !lottery.is_active {
             if lottery.winning_ticket_id.is_some() {
                 return Err(ErrorCode::WinnerAlreadySelected.into());
             } else {
                  return Err(ErrorCode::LotteryNotActive.into());
             }
         }
        if lottery.winning_ticket_id.is_some() {
            return Err(ErrorCode::WinnerAlreadySelected.into());
        }

        let total_tickets = lottery.last_ticket_id;
        if total_tickets == 0 {
            return Err(ErrorCode::NoParticipants.into());
        }

        let clock = Clock::get()?;
        let slot_hash = hash(&clock.slot.to_le_bytes());
        let hash_bytes = slot_hash.as_ref();
        let winning_index = (u64::from_le_bytes(hash_bytes[0..8].try_into().map_err(|_| ErrorCode::HashingError)?) % total_tickets as u64) as u32;

        lottery.winning_ticket_id = Some(winning_index);
        lottery.is_active = false;

        msg!("Winning Ticket ID selected: {}", winning_index);
        Ok(())
    }

   // Winning user claims the prize using their winning ticket
   pub fn claim_prize(ctx: Context<ClaimPrize>) -> Result<()> {
        let lottery = &mut ctx.accounts.lottery;
        let ticket = &mut ctx.accounts.ticket;
        let user = &ctx.accounts.user;

        let winning_ticket_id = match lottery.winning_ticket_id {
            Some(id) => id,
            None => return Err(ErrorCode::NoWinnerSelected.into()),
        };

        if ticket.id != winning_ticket_id {
             msg!("Claiming Ticket ID: {}, Winning Ticket ID: {}", ticket.id, winning_ticket_id);
            return Err(ErrorCode::NotWinner.into());
        }

        if lottery.total_prize == 0 {
             return Err(ErrorCode::PrizePoolEmpty.into());
        }

        let prize_amount = lottery.total_prize;
        let lottery_lamports = **lottery.to_account_info().try_borrow_lamports()?;
        if lottery_lamports < prize_amount {
            return Err(ErrorCode::InsufficientLotteryBalance.into());
        }
         **lottery.to_account_info().try_borrow_mut_lamports()? = lottery_lamports.checked_sub(prize_amount)
             .ok_or(ErrorCode::Overflow)?;
         **user.to_account_info().try_borrow_mut_lamports()? = user.to_account_info().lamports()
             .checked_add(prize_amount)
             .ok_or(ErrorCode::Overflow)?;

        ticket.claimed = true;
        lottery.total_prize = 0;

        msg!("Prize claimed! Winner Address: {}, Amount: {} lamports, Winning Ticket ID: {}, Winner's Chosen Number: {}",
            user.key(), prize_amount, winning_ticket_id, ticket.lottery_number);
        Ok(())
   }

    // Read-only function to check if a given ticket ID is the winner
    pub fn get_ticket_status(ctx: Context<GetTicketStatus>, ticket_id_to_check: u32) -> Result<bool> {
        let lottery = &ctx.accounts.lottery;

        // Check if a winner has actually been selected
        match lottery.winning_ticket_id {
            Some(winning_id) => {
                // Compare the stored winning ID with the ID we want to check
                let is_winner = winning_id == ticket_id_to_check;
                msg!("Checked Ticket ID: {}, Winning Ticket ID: {}, Is Winner: {}",
                    ticket_id_to_check, winning_id, is_winner);
                Ok(is_winner) // Return true if it matches, false otherwise
            }
            None => {
                // Winner hasn't been picked yet for this lottery
                msg!("Winner not selected yet for lottery {}", lottery.key());
                Err(ErrorCode::NoWinnerSelected.into()) // Return error if winner not picked
            }
        }
    }
}

#[derive(Accounts)]
pub struct CreateLottery<'info> {
    #[account(
        init,
        payer = authority,
        space = 8 + size_of::<Lottery>()+ (32 * 10),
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

#[derive(Accounts)]
pub struct GetTicketStatus<'info> {
    pub lottery: Account<'info, Lottery>,
}

#[account]
pub struct Lottery {
    pub authority: Pubkey,
    pub ticket_price: u64,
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
    #[msg("Lottery is not active")]
    LotteryNotActive,
    #[msg("Unauthorized access")]
    Unauthorized,
    #[msg("Winner has not been selected yet")] 
    NoWinnerSelected,
    #[msg("No participants have bought tickets")]
    NoParticipants,
    #[msg("Your ticket ID does not match the winning ticket ID")]
    NotWinner,
    #[msg("This ticket's prize has already been claimed")]
    PrizeAlreadyClaimed,
    #[msg("Invalid lottery number chosen. Must be between 1 and 10000")]
    InvalidLotteryNumber,
    #[msg("Calculation resulted in overflow/underflow")]
    Overflow,
    #[msg("Winner has already been selected for this lottery")]
    WinnerAlreadySelected,
    #[msg("The ticket provided does not belong to the specified lottery")]
    LotteryMismatch,
    #[msg("The ticket owner does not match the signer")]
    TicketUserMismatch,
    #[msg("The lottery account does not have enough SOL to pay the prize")]
    InsufficientLotteryBalance,
    #[msg("The prize pool is empty (potentially already claimed)")]
    PrizePoolEmpty,
    #[msg("Error during hashing process")]
    HashingError,
}

