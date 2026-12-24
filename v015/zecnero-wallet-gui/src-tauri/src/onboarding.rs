//! The "did you write it down" check.
//!
//! The words are held here, in the Rust process, from `Wallet::create` (or
//! `Wallet::reveal_seed` after an interrupted setup) until the check passes
//! or setup is abandoned. The page gets the words once to display them, and
//! later only three candidate words per checked position; the answers never
//! leave this module.

use rand::seq::SliceRandom;
use rand::Rng;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

/// Number of positions the user is asked about.
pub const CHECKED: usize = 3;
/// Candidates shown per position, including the right one.
const OPTIONS: usize = 3;

pub struct Onboarding {
    words: Zeroizing<Vec<String>>,
    revealed: bool,
    /// Zero-based positions of the current challenge.
    challenge: Option<Vec<usize>>,
    /// The wallet file was created by this app run and nothing has been
    /// shown from it yet except the phrase, so abandoning setup may delete it.
    pub created_here: bool,
}

#[derive(Serialize, Debug)]
pub struct Question {
    /// One-based position, as printed next to the word on the seed screen.
    pub n: usize,
    pub opts: Vec<String>,
}

#[derive(Deserialize, Debug)]
pub struct Answer {
    pub n: usize,
    pub w: String,
}

impl Onboarding {
    pub fn new(words: Vec<String>, created_here: bool) -> Self {
        Onboarding {
            words: Zeroizing::new(words),
            revealed: false,
            challenge: None,
            created_here,
        }
    }

    /// Hands out the words the first time only.
    pub fn reveal(&mut self) -> Option<Vec<String>> {
        if self.revealed {
            return None;
        }
        self.revealed = true;
        Some(self.words.to_vec())
    }

    pub fn challenge<R: Rng>(&mut self, rng: &mut R) -> Result<Vec<Question>, String> {
        if !self.revealed {
            return Err("The recovery phrase has not been shown yet.".into());
        }
        let len = self.words.len();
        if len < CHECKED + OPTIONS {
            return Err("Recovery phrase is too short to check.".into());
        }
        let mut positions: Vec<usize> = (0..len).collect();
        positions.shuffle(rng);
        let mut picked: Vec<usize> = positions[..CHECKED].to_vec();
        picked.sort_unstable();

        let mut questions = Vec::with_capacity(CHECKED);
        for &p in &picked {
            let answer = &self.words[p];
            // Decoys come from the same phrase so every candidate is a
            // plausible BIP-39 word; words equal to the answer are skipped
            // because phrases may repeat a word.
            let mut others: Vec<&String> = self.words.iter().filter(|w| *w != answer).collect();
            others.sort();
            others.dedup();
            others.shuffle(rng);
            if others.len() < OPTIONS - 1 {
                return Err("Recovery phrase has too few distinct words to check.".into());
            }
            let mut opts: Vec<String> =
                others[..OPTIONS - 1].iter().map(|w| (*w).clone()).collect();
            opts.push(answer.clone());
            opts.shuffle(rng);
            questions.push(Question { n: p + 1, opts });
        }
        self.challenge = Some(picked);
        Ok(questions)
    }

    /// Checks the answers against the current challenge. Any outcome other
    /// than a full match clears the challenge, so a new one must be fetched
    /// and positions can't be probed one at a time.
    pub fn check(&mut self, answers: &[Answer]) -> bool {
        let Some(positions) = self.challenge.take() else {
            return false;
        };
        if answers.len() != positions.len() {
            return false;
        }
        positions.iter().all(|&p| {
            answers
                .iter()
                .find(|a| a.n == p + 1)
                .is_some_and(|a| a.w == self.words[p])
        })
    }

    pub fn phrase_matches(&self, check: impl FnOnce(&str) -> bool) -> bool {
        let joined = Zeroizing::new(self.words.join(" "));
        check(&joined)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::rngs::StdRng;
    use rand::SeedableRng;

    fn words() -> Vec<String> {
        (0..24).map(|i| format!("word{i}")).collect()
    }

    #[test]
    fn reveals_once() {
        let mut o = Onboarding::new(words(), true);
        assert_eq!(o.reveal().unwrap().len(), 24);
        assert!(o.reveal().is_none());
    }

    #[test]
    fn challenge_requires_reveal() {
        let mut o = Onboarding::new(words(), true);
        assert!(o.challenge(&mut StdRng::seed_from_u64(1)).is_err());
    }

    #[test]
    fn right_answers_pass_and_wrong_fail() {
        let mut rng = StdRng::seed_from_u64(7);
        let mut o = Onboarding::new(words(), true);
        o.reveal();
        let qs = o.challenge(&mut rng).unwrap();
        assert_eq!(qs.len(), CHECKED);
        for q in &qs {
            assert_eq!(q.opts.len(), OPTIONS);
            assert!(q.opts.contains(&format!("word{}", q.n - 1)));
        }
        let right: Vec<Answer> = qs
            .iter()
            .map(|q| Answer {
                n: q.n,
                w: format!("word{}", q.n - 1),
            })
            .collect();
        assert!(o.check(&right));

        let qs = o.challenge(&mut rng).unwrap();
        let mut wrong: Vec<Answer> = qs
            .iter()
            .map(|q| Answer {
                n: q.n,
                w: format!("word{}", q.n - 1),
            })
            .collect();
        wrong[1].w = "nope".into();
        assert!(!o.check(&wrong));
        // The failed challenge is gone; resubmitting right answers to it fails.
        let right: Vec<Answer> = qs
            .iter()
            .map(|q| Answer {
                n: q.n,
                w: format!("word{}", q.n - 1),
            })
            .collect();
        assert!(!o.check(&right));
    }

    #[test]
    fn answers_for_other_positions_fail() {
        let mut o = Onboarding::new(words(), true);
        o.reveal();
        let qs = o.challenge(&mut StdRng::seed_from_u64(3)).unwrap();
        let shifted: Vec<Answer> = qs
            .iter()
            .map(|q| Answer {
                n: q.n % 24 + 1,
                w: format!("word{}", q.n % 24),
            })
            .collect();
        assert!(!o.check(&shifted));
    }

    #[test]
    fn repeated_word_is_never_its_own_decoy() {
        let mut w = words();
        w[5] = "same".into();
        w[9] = "same".into();
        let mut o = Onboarding::new(w, true);
        o.reveal();
        for seed in 0..200 {
            for q in o.challenge(&mut StdRng::seed_from_u64(seed)).unwrap() {
                let mut sorted = q.opts.clone();
                sorted.sort();
                sorted.dedup();
                assert_eq!(sorted.len(), OPTIONS);
            }
        }
    }
}
