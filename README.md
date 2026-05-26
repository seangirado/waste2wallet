# Waste2Wallet

Decentralized recycling-to-earn system where waste collectors receive instant USDC rewards on Stellar.

## Problem

Informal waste collectors in Southeast Asia lose 20-40% of recyclable value to middlemen opacity and lack verifiable transaction records for financial inclusion.

## Solution

Collectors submit waste at verified junkshops, triggering Soroban smart contracts that calculate and instantly transfer USDC rewards—creating immutable proof of environmental contribution.

## Stellar Features Used

- **USDC on Stellar**: Near-zero fee instant payouts
- **Soroban Smart Contracts**: On-chain verification and reward logic
- **Custom Assets**: W2W loyalty/governance tokens
- **Trustlines**: User opt-in for token receipt

## Hackathon Timeline

| Day | Milestone |
|-----|-----------|
| 1 | Smart contract development + unit tests |
| 2 | Testnet deployment + CLI verification |
| 3 | Mobile PWA frontend (React + Freighter) |
| 4 | Integration testing + demo prep |
| 5 | Pitch deck + video recording |

## Vision & Impact

- **15M+ informal waste workers** across SEA as target users
- **Bankable reputation data** from immutable recycling history
- **Carbon credit marketplace** integration for corporate buyers
- **Financial inclusion** through portable, verifiable income records

## Prerequisites

- [Rust](https://rustup.rs/) (1.74+)
- [Soroban CLI](https://soroban.stellar.org/docs/getting-started/setup) (21.0+)
- Stellar Testnet account with XLM

## Build

```bash
soroban contract build

#deployed contract
CBWU556XY4F3QEXTDVQZ2FMWWLRCX6JW76SYYG4M3ELSEPRT5KVZ3KIN

#proof
![alt text](Screenshot.png)