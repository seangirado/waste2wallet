#![no_std]

use soroban_sdk::{
    contract, contractimpl, contracttype, symbol_short, token, Address, Env, Map, Symbol, Vec,
};

// ============================================================================
// STORAGE KEYS
// ============================================================================

const ADMIN: Symbol = symbol_short!("ADMIN");
const USERS: Symbol = symbol_short!("USERS");
const SUBMISSIONS: Symbol = symbol_short!("SUBMITS");
const JUNKSHOPS: Symbol = symbol_short!("JSHOPS");
const RATES: Symbol = symbol_short!("RATES");
const REWARD_TOKEN: Symbol = symbol_short!("RWDTOKEN");
const SUBMISSION_COUNTER: Symbol = symbol_short!("SUBCTR");

// ============================================================================
// DATA TYPES
// ============================================================================

/// Represents a registered user (waste collector)
#[contracttype]
#[derive(Clone)]
pub struct User {
    pub address: Address,
    pub total_weight_kg: u64,      // Lifetime kg submitted (scaled by 1000 for 3 decimals)
    pub total_rewards: u64,         // Lifetime rewards earned (in token smallest unit)
    pub submission_count: u32,      // Number of successful submissions
    pub registered_at: u64,         // Ledger timestamp of registration
}

/// Represents a single waste submission
#[contracttype]
#[derive(Clone)]
pub struct WasteSubmission {
    pub id: u64,
    pub collector: Address,
    pub junkshop: Address,
    pub material_type: Symbol,      // e.g., "PLASTIC", "METAL", "PAPER", "GLASS"
    pub weight_kg: u64,             // Weight in grams (divide by 1000 for kg)
    pub reward_amount: u64,         // Calculated reward in token smallest unit
    pub verified: bool,             // Whether junkshop has verified
    pub claimed: bool,              // Whether reward has been claimed
    pub submitted_at: u64,          // Ledger timestamp
}

/// Material rates stored as reward per kg (in token smallest unit)
#[contracttype]
#[derive(Clone)]
pub struct MaterialRate {
    pub material_type: Symbol,
    pub rate_per_kg: u64,           // Reward amount per kg
    pub active: bool,
}

// ============================================================================
// CONTRACT DEFINITION
// ============================================================================

#[contract]
pub struct Waste2WalletContract;

#[contractimpl]
impl Waste2WalletContract {
    // ========================================================================
    // INITIALIZATION
    // ========================================================================

    /// Initialize the contract with admin and reward token address
    /// Called once after deployment to set up the contract state
    ///
    /// # Arguments
    /// * `admin` - Address with administrative privileges
    /// * `reward_token` - Stellar asset contract address for USDC/reward payouts
    pub fn initialize(env: Env, admin: Address, reward_token: Address) {
        // Prevent re-initialization by checking if admin already exists
        if env.storage().instance().has(&ADMIN) {
            panic!("Contract already initialized");
        }

        // Store admin address for privileged operations
        env.storage().instance().set(&ADMIN, &admin);

        // Store the reward token contract address (USDC or custom token)
        env.storage().instance().set(&REWARD_TOKEN, &reward_token);

        // Initialize submission counter to 0
        env.storage().instance().set(&SUBMISSION_COUNTER, &0u64);

        // Initialize empty maps for users, submissions, junkshops, and rates
        let empty_user_map: Map<Address, User> = Map::new(&env);
        let empty_submission_map: Map<u64, WasteSubmission> = Map::new(&env);
        let empty_junkshop_vec: Vec<Address> = Vec::new(&env);
        let empty_rates_map: Map<Symbol, MaterialRate> = Map::new(&env);

        env.storage().instance().set(&USERS, &empty_user_map);
        env.storage().instance().set(&SUBMISSIONS, &empty_submission_map);
        env.storage().instance().set(&JUNKSHOPS, &empty_junkshop_vec);
        env.storage().instance().set(&RATES, &empty_rates_map);
    }

    // ========================================================================
    // ADMIN FUNCTIONS
    // ========================================================================

    /// Register a junkshop as an authorized verifier
    /// Only admin can add junkshops to prevent unauthorized verification
    ///
    /// # Arguments
    /// * `junkshop` - Address of the junkshop to authorize
    pub fn register_junkshop(env: Env, junkshop: Address) {
        let admin: Address = env.storage().instance().get(&ADMIN).unwrap();
        admin.require_auth();

        let mut junkshops: Vec<Address> = env.storage().instance().get(&JUNKSHOPS).unwrap();

        // Check if junkshop is already registered to prevent duplicates
        for i in 0..junkshops.len() {
            if junkshops.get(i).unwrap() == junkshop {
                panic!("Junkshop already registered");
            }
        }

        junkshops.push_back(junkshop);
        env.storage().instance().set(&JUNKSHOPS, &junkshops);
    }

    /// Set the reward rate for a specific material type
    /// Rates are stored as smallest token unit per kilogram
    ///
    /// # Arguments
    /// * `material_type` - Symbol identifying material (e.g., "PLASTIC")
    /// * `rate_per_kg` - Reward amount per kg in token smallest unit
    pub fn set_material_rate(env: Env, material_type: Symbol, rate_per_kg: u64) {
        let admin: Address = env.storage().instance().get(&ADMIN).unwrap();
        admin.require_auth();

        let mut rates: Map<Symbol, MaterialRate> = env.storage().instance().get(&RATES).unwrap();

        let rate = MaterialRate {
            material_type: material_type.clone(),
            rate_per_kg,
            active: true,
        };

        rates.set(material_type, rate);
        env.storage().instance().set(&RATES, &rates);
    }

    // ========================================================================
    // USER FUNCTIONS
    // ========================================================================

    /// Register a new user (waste collector) in the system
    /// Users must register before submitting waste to track their history
    ///
    /// # Arguments
    /// * `user_address` - Stellar address of the collector
    pub fn register_user(env: Env, user_address: Address) {
        // Require the user to authorize their own registration
        user_address.require_auth();

        let mut users: Map<Address, User> = env.storage().instance().get(&USERS).unwrap();

        // Prevent duplicate registrations
        if users.contains_key(user_address.clone()) {
            panic!("User already registered");
        }

        // Create new user with zero stats
        let user = User {
            address: user_address.clone(),
            total_weight_kg: 0,
            total_rewards: 0,
            submission_count: 0,
            registered_at: env.ledger().timestamp(),
        };

        users.set(user_address, user);
        env.storage().instance().set(&USERS, &users);
    }

    /// Submit waste for verification and reward
    /// Creates a pending submission that requires junkshop verification
    ///
    /// # Arguments
    /// * `collector` - Address of the waste collector
    /// * `junkshop` - Address of the junkshop receiving the waste
    /// * `material_type` - Type of material being submitted
    /// * `weight_grams` - Weight of material in grams
    ///
    /// # Returns
    /// * `u64` - Submission ID for tracking
    pub fn submit_waste(
        env: Env,
        collector: Address,
        junkshop: Address,
        material_type: Symbol,
        weight_grams: u64,
    ) -> u64 {
        // Collector must authorize the submission
        collector.require_auth();

        // Validate collector is registered
        let users: Map<Address, User> = env.storage().instance().get(&USERS).unwrap();
        if !users.contains_key(collector.clone()) {
            panic!("User not registered");
        }

        // Validate junkshop is authorized
        let junkshops: Vec<Address> = env.storage().instance().get(&JUNKSHOPS).unwrap();
        let mut junkshop_found = false;
        for i in 0..junkshops.len() {
            if junkshops.get(i).unwrap() == junkshop {
                junkshop_found = true;
                break;
            }
        }
        if !junkshop_found {
            panic!("Junkshop not authorized");
        }

        // Validate material type has a rate set
        let rates: Map<Symbol, MaterialRate> = env.storage().instance().get(&RATES).unwrap();
        if !rates.contains_key(material_type.clone()) {
            panic!("Material type not supported");
        }

        // Validate weight is positive
        if weight_grams == 0 {
            panic!("Weight must be greater than zero");
        }

        // Generate unique submission ID
        let mut counter: u64 = env.storage().instance().get(&SUBMISSION_COUNTER).unwrap();
        counter += 1;
        env.storage().instance().set(&SUBMISSION_COUNTER, &counter);

        // Create submission in pending state (not verified, not claimed)
        let submission = WasteSubmission {
            id: counter,
            collector: collector.clone(),
            junkshop,
            material_type,
            weight_kg: weight_grams, // Stored as grams, converted on calculation
            reward_amount: 0,        // Calculated during verification
            verified: false,
            claimed: false,
            submitted_at: env.ledger().timestamp(),
        };

        let mut submissions: Map<u64, WasteSubmission> =
            env.storage().instance().get(&SUBMISSIONS).unwrap();
        submissions.set(counter, submission);
        env.storage().instance().set(&SUBMISSIONS, &submissions);

        counter
    }

    /// Verify a waste submission by the designated junkshop
    /// This confirms the material was received and calculates the reward
    ///
    /// # Arguments
    /// * `submission_id` - ID of the submission to verify
    pub fn verify_waste(env: Env, submission_id: u64) {
        let mut submissions: Map<u64, WasteSubmission> =
            env.storage().instance().get(&SUBMISSIONS).unwrap();

        // Get the submission or panic if not found
        let mut submission = submissions
            .get(submission_id)
            .expect("Submission not found");

        // Only the designated junkshop can verify
        submission.junkshop.require_auth();

        // Prevent double verification
        if submission.verified {
            panic!("Submission already verified");
        }

        // Calculate reward based on material rate
        let rates: Map<Symbol, MaterialRate> = env.storage().instance().get(&RATES).unwrap();
        let rate = rates
            .get(submission.material_type.clone())
            .expect("Material rate not found");

        // Calculate reward: (weight_grams * rate_per_kg) / 1000
        // This gives us the correct reward for the actual weight
        let reward = (submission.weight_kg * rate.rate_per_kg) / 1000;

        submission.verified = true;
        submission.reward_amount = reward;

        submissions.set(submission_id, submission);
        env.storage().instance().set(&SUBMISSIONS, &submissions);
    }

    /// Calculate the reward for a submission without modifying state
    /// Useful for UI to display expected reward before verification
    ///
    /// # Arguments
    /// * `material_type` - Type of material
    /// * `weight_grams` - Weight in grams
    ///
    /// # Returns
    /// * `u64` - Expected reward amount
    pub fn calculate_reward(env: Env, material_type: Symbol, weight_grams: u64) -> u64 {
        let rates: Map<Symbol, MaterialRate> = env.storage().instance().get(&RATES).unwrap();
        let rate = rates.get(material_type).expect("Material rate not found");

        (weight_grams * rate.rate_per_kg) / 1000
    }

    /// Claim reward for a verified submission
    /// Transfers tokens from contract to collector and updates user stats
    ///
    /// # Arguments
    /// * `submission_id` - ID of the verified submission to claim
    pub fn claim_reward(env: Env, submission_id: u64) {
        let mut submissions: Map<u64, WasteSubmission> =
            env.storage().instance().get(&SUBMISSIONS).unwrap();

        let mut submission = submissions
            .get(submission_id)
            .expect("Submission not found");

        // Only the collector can claim their reward
        submission.collector.require_auth();

        // Validate submission state
        if !submission.verified {
            panic!("Submission not verified");
        }
        if submission.claimed {
            panic!("Reward already claimed");
        }

        // Mark as claimed before transfer (reentrancy protection)
        submission.claimed = true;
        submissions.set(submission_id, submission.clone());
        env.storage().instance().set(&SUBMISSIONS, &submissions);

        // Update user statistics
        let mut users: Map<Address, User> = env.storage().instance().get(&USERS).unwrap();
        let mut user = users.get(submission.collector.clone()).unwrap();

        user.total_weight_kg += submission.weight_kg;
        user.total_rewards += submission.reward_amount;
        user.submission_count += 1;

        users.set(submission.collector.clone(), user);
        env.storage().instance().set(&USERS, &users);

        // Transfer reward tokens to collector
        let reward_token_address: Address =
            env.storage().instance().get(&REWARD_TOKEN).unwrap();
        let token_client = token::Client::new(&env, &reward_token_address);

        // Transfer from contract to collector
        token_client.transfer(
            &env.current_contract_address(),
            &submission.collector,
            &(submission.reward_amount as i128),
        );
    }

    // ========================================================================
    // VIEW FUNCTIONS
    // ========================================================================

    /// Get user details by address
    pub fn get_user(env: Env, user_address: Address) -> User {
        let users: Map<Address, User> = env.storage().instance().get(&USERS).unwrap();
        users.get(user_address).expect("User not found")
    }

    /// Get submission details by ID
    pub fn get_submission(env: Env, submission_id: u64) -> WasteSubmission {
        let submissions: Map<u64, WasteSubmission> =
            env.storage().instance().get(&SUBMISSIONS).unwrap();
        submissions.get(submission_id).expect("Submission not found")
    }

    /// Get material rate by type
    pub fn get_material_rate(env: Env, material_type: Symbol) -> MaterialRate {
        let rates: Map<Symbol, MaterialRate> = env.storage().instance().get(&RATES).unwrap();
        rates.get(material_type).expect("Material rate not found")
    }

    /// Check if an address is a registered junkshop
    pub fn is_junkshop(env: Env, address: Address) -> bool {
        let junkshops: Vec<Address> = env.storage().instance().get(&JUNKSHOPS).unwrap();
        for i in 0..junkshops.len() {
            if junkshops.get(i).unwrap() == address {
                return true;
            }
        }
        false
    }
}
