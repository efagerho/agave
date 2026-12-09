use {
    crate::{
        stats::VoteVerificationStats,
        unverified_votes_batch::{UnverifiedBatch, UnverifiedVotePayload},
        verified_batch::VerifiedBatch,
    },
    agave_votor_messages::{stake::NonZeroStake, wire::VotePayloadToSign},
    rayon::ThreadPool,
    solana_pubkey::Pubkey,
};

pub(crate) struct Batch {
    batch_state: BatchState,
}

impl Batch {
    pub(crate) fn new(
        vote_payload_to_sign: VotePayloadToSign,
        batch: Vec<UnverifiedVotePayload>,
        max_validators: usize,
    ) -> Self {
        let unverified_batch = UnverifiedBatch::new(vote_payload_to_sign, batch, max_validators);
        let batch_state = BatchState::Unverified(unverified_batch);
        Self { batch_state }
    }

    pub(crate) fn push(&mut self, payloads: impl Iterator<Item = UnverifiedVotePayload>) {
        self.batch_state.push(payloads);
    }

    #[must_use]
    pub(super) fn verify(&mut self, thread_pool: &ThreadPool) -> (usize, VoteVerificationStats) {
        self.batch_state.verify(thread_pool)
    }

    pub(super) fn into_verified(self) -> (Option<VerifiedBatch>, Vec<(Pubkey, NonZeroStake)>) {
        match self.batch_state {
            BatchState::Verified { batch, failures } => (batch, failures),
            BatchState::Unverified(_) => unreachable!("batch must be verified before sending"),
        }
    }
}

/// To avoid having to allocate memory for `VerifiedBatch`, this enum exists to reuse the memory
/// for the `UnverifiedBatch` when it is verified and a `VerifiedBatch` is produced.
enum BatchState {
    Unverified(UnverifiedBatch),
    Verified {
        batch: Option<VerifiedBatch>,
        failures: Vec<(Pubkey, NonZeroStake)>,
    },
}

impl BatchState {
    #[must_use]
    fn verify(&mut self, thread_pool: &ThreadPool) -> (usize, VoteVerificationStats) {
        match self {
            Self::Unverified(unverified_batch) => {
                let num_votes_to_sigverify = unverified_batch.len();
                let (verified_batch, failures, stats) = unverified_batch.verify(thread_pool);
                *self = Self::Verified {
                    batch: verified_batch,
                    failures,
                };
                (num_votes_to_sigverify, stats)
            }
            Self::Verified { .. } => unreachable!("Invalid state"),
        }
    }

    fn push(&mut self, payloads: impl Iterator<Item = UnverifiedVotePayload>) {
        match self {
            Self::Unverified(unverified_batch) => {
                unverified_batch.push(payloads);
            }
            Self::Verified { .. } => unreachable!("Invalid state"),
        }
    }
}
