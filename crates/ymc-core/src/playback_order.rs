//! Pure shuffle-order helpers ported from the TypeScript player.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackAdvanceInput {
    pub queue_length: usize,
    pub queue_index: usize,
    pub playback_order: Option<Vec<usize>>,
    pub shuffle: bool,
    pub should_loop: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackAdvanceResult {
    pub queue_index: usize,
    pub playback_order: Option<Vec<usize>>,
    pub advanced: bool,
}

fn fisher_yates(length: usize, rng: &mut impl FnMut() -> u64) -> Vec<usize> {
    let mut order: Vec<usize> = (0..length).collect();
    if length <= 1 {
        return order;
    }
    for i in (1..length).rev() {
        let j = (rng() as usize) % (i + 1);
        order.swap(i, j);
    }
    order
}

fn default_rng() -> impl FnMut() -> u64 {
    let mut state = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9e37_79b9_7f4a_7c15)
        ^ 0xA5A5_5A5A_1234_5678;
    move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    }
}

/// Shuffled queue indices with `start_at` rotated to the front of playback order.
pub fn build_shuffled_order(length: usize, start_at: usize) -> Vec<usize> {
    build_shuffled_order_with(length, start_at, &mut default_rng())
}

pub fn build_shuffled_order_with(
    length: usize,
    start_at: usize,
    rng: &mut impl FnMut() -> u64,
) -> Vec<usize> {
    if length <= 1 {
        return if length == 1 { vec![0] } else { Vec::new() };
    }
    let order = fisher_yates(length, rng);
    let Some(start_pos) = order.iter().position(|&i| i == start_at) else {
        return order;
    };
    if start_pos == 0 {
        return order;
    }
    let mut rotated = order[start_pos..].to_vec();
    rotated.extend_from_slice(&order[..start_pos]);
    rotated
}

pub fn resolve_playback_order(
    shuffle: bool,
    queue_length: usize,
    start_at: usize,
) -> Option<Vec<usize>> {
    if !shuffle || queue_length <= 1 {
        return None;
    }
    Some(build_shuffled_order(queue_length, start_at))
}

pub fn append_index_to_playback_order(
    playback_order: Option<&[usize]>,
    new_index: usize,
    shuffle: bool,
    queue_length: usize,
    start_at: usize,
) -> Option<Vec<usize>> {
    if !shuffle || queue_length <= 1 {
        return None;
    }
    if let Some(order) = playback_order {
        if !order.is_empty() {
            let mut next = order.to_vec();
            next.push(new_index);
            return Some(next);
        }
    }
    Some(build_shuffled_order(queue_length, start_at))
}

pub fn remove_index_from_playback_order(
    playback_order: Option<&[usize]>,
    removed_index: usize,
) -> Option<Vec<usize>> {
    let order = playback_order?;
    let next: Vec<usize> = order
        .iter()
        .copied()
        .filter(|&index| index != removed_index)
        .map(|index| {
            if index > removed_index {
                index - 1
            } else {
                index
            }
        })
        .collect();
    if next.len() > 1 {
        Some(next)
    } else {
        None
    }
}

pub fn has_next_in_playback_order(input: &PlaybackAdvanceInput) -> bool {
    let PlaybackAdvanceInput {
        queue_length,
        queue_index,
        playback_order,
        shuffle,
        should_loop,
    } = input;
    if *queue_length == 0 {
        return false;
    }
    if *should_loop && *queue_length > 0 {
        return true;
    }
    if *shuffle && *queue_length > 1 {
        let order = match playback_order {
            Some(order) if order.len() > 1 => order.clone(),
            _ => build_shuffled_order(*queue_length, *queue_index),
        };
        match order.iter().position(|&i| i == *queue_index) {
            None => order.len() > 1,
            Some(pos) => pos + 1 < order.len(),
        }
    } else {
        *queue_index + 1 < *queue_length
    }
}

pub fn advance_in_playback_order(input: &PlaybackAdvanceInput) -> PlaybackAdvanceResult {
    let PlaybackAdvanceInput {
        queue_length,
        queue_index,
        shuffle,
        should_loop,
        ..
    } = *input;
    let mut playback_order = input.playback_order.clone();

    if queue_length == 0 {
        return PlaybackAdvanceResult {
            queue_index,
            playback_order,
            advanced: false,
        };
    }

    if shuffle && queue_length > 1 {
        if playback_order.as_ref().map(|o| o.len()).unwrap_or(0) <= 1 {
            playback_order = Some(build_shuffled_order(queue_length, queue_index));
        }
        let order = playback_order.as_mut().expect("shuffle order");
        let mut order_pos = order.iter().position(|&i| i == queue_index);
        if order_pos.is_none() {
            *order = build_shuffled_order(queue_length, queue_index);
            order_pos = Some(0);
        }
        let order_pos = order_pos.unwrap_or(0);
        let mut next_order_pos = order_pos + 1;
        if next_order_pos >= order.len() {
            if !should_loop {
                return PlaybackAdvanceResult {
                    queue_index,
                    playback_order,
                    advanced: false,
                };
            }
            next_order_pos = 0;
        }
        let Some(&next_index) = order.get(next_order_pos) else {
            return PlaybackAdvanceResult {
                queue_index,
                playback_order,
                advanced: false,
            };
        };
        return PlaybackAdvanceResult {
            queue_index: next_index,
            playback_order,
            advanced: true,
        };
    }

    let next_index = queue_index + 1;
    if next_index >= queue_length {
        if !should_loop {
            return PlaybackAdvanceResult {
                queue_index,
                playback_order: None,
                advanced: false,
            };
        }
        return PlaybackAdvanceResult {
            queue_index: 0,
            playback_order: None,
            advanced: true,
        };
    }

    PlaybackAdvanceResult {
        queue_index: next_index,
        playback_order: None,
        advanced: true,
    }
}

pub fn previous_in_playback_order(
    queue_length: usize,
    queue_index: usize,
    playback_order: Option<Vec<usize>>,
    shuffle: bool,
) -> PlaybackAdvanceResult {
    if queue_length == 0 {
        return PlaybackAdvanceResult {
            queue_index,
            playback_order,
            advanced: false,
        };
    }

    if shuffle {
        if let Some(order) = playback_order.as_ref() {
            if order.len() > 1 {
                let order_pos = order.iter().position(|&i| i == queue_index).unwrap_or(0);
                let prev_order_pos = if order_pos == 0 { 0 } else { order_pos - 1 };
                let prev_index = order.get(prev_order_pos).copied().unwrap_or(0);
                return PlaybackAdvanceResult {
                    queue_index: prev_index,
                    playback_order,
                    advanced: prev_index != queue_index || order_pos > 0,
                };
            }
        }
    }

    let prev_index = queue_index.saturating_sub(1);
    PlaybackAdvanceResult {
        queue_index: prev_index,
        playback_order: if shuffle { playback_order } else { None },
        advanced: prev_index != queue_index,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shuffled_order_keeps_start_at_front() {
        let mut seed = 1u64;
        let mut rng = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            seed
        };
        let order = build_shuffled_order_with(5, 3, &mut rng);
        assert_eq!(order[0], 3);
        let mut sorted = order.clone();
        sorted.sort();
        assert_eq!(sorted, vec![0, 1, 2, 3, 4]);
    }

    #[test]
    fn has_next_false_at_shuffle_end_without_loop() {
        assert!(!has_next_in_playback_order(&PlaybackAdvanceInput {
            queue_length: 3,
            queue_index: 1,
            playback_order: Some(vec![0, 2, 1]),
            shuffle: true,
            should_loop: false,
        }));
    }

    #[test]
    fn has_next_true_when_looping() {
        assert!(has_next_in_playback_order(&PlaybackAdvanceInput {
            queue_length: 3,
            queue_index: 1,
            playback_order: Some(vec![0, 2, 1]),
            shuffle: true,
            should_loop: true,
        }));
    }

    #[test]
    fn advance_stops_at_end_without_loop() {
        let result = advance_in_playback_order(&PlaybackAdvanceInput {
            queue_length: 3,
            queue_index: 1,
            playback_order: Some(vec![0, 2, 1]),
            shuffle: true,
            should_loop: false,
        });
        assert!(!result.advanced);
        assert_eq!(result.queue_index, 1);
    }

    #[test]
    fn advance_wraps_with_loop() {
        let result = advance_in_playback_order(&PlaybackAdvanceInput {
            queue_length: 3,
            queue_index: 1,
            playback_order: Some(vec![0, 2, 1]),
            shuffle: true,
            should_loop: true,
        });
        assert!(result.advanced);
        assert_eq!(result.queue_index, 0);
    }

    #[test]
    fn sequential_advance_past_start() {
        let result = advance_in_playback_order(&PlaybackAdvanceInput {
            queue_length: 3,
            queue_index: 1,
            playback_order: None,
            shuffle: false,
            should_loop: false,
        });
        assert!(result.advanced);
        assert_eq!(result.queue_index, 2);
    }

    #[test]
    fn append_without_reshuffle() {
        assert_eq!(
            append_index_to_playback_order(Some(&[1, 0, 2]), 3, true, 4, 1),
            Some(vec![1, 0, 2, 3])
        );
    }

    #[test]
    fn remove_remaps_higher_indices() {
        assert_eq!(
            remove_index_from_playback_order(Some(&[0, 2, 1, 3]), 1),
            Some(vec![0, 1, 2])
        );
    }
}
