//! Frame rate from the moments a game presented its frames.

use std::collections::{HashMap, VecDeque};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frames {
    /// Average over the last second.
    pub fps: f32,
    /// "1% low": the rate of the slowest frames in the whole window.
    pub low: f32,
}

const SECOND: i64 = 10_000_000;

/// `presents` are timestamps in 100 ns units, oldest first. `None` until there
/// are two of them to measure between.
pub fn frame_stats(presents: &[i64]) -> Option<Frames> {
    let last = *presents.last()?;
    // The interval that straddles the one-second mark counts too, so even a
    // game below 1 FPS gets a figure.
    let start = presents
        .iter()
        .rposition(|&time| last - time >= SECOND)
        .unwrap_or(0);
    let recent = &presents[start..];
    let span = last - recent[0];
    if span <= 0 {
        return None;
    }
    let fps = (recent.len() - 1) as f32 * SECOND as f32 / span as f32;

    let mut intervals: Vec<i64> = presents.windows(2).map(|p| p[1] - p[0]).collect();
    intervals.sort_unstable();
    // The 99th percentile frame time.
    let slow = intervals[(intervals.len() - 1) * 99 / 100].max(1);
    Some(Frames {
        fps,
        low: (SECOND as f32 / slow as f32).min(fps),
    })
}

/// The swapchain and flags of a Direct3D present event: a pointer of the game's
/// size, then a 32-bit word.
pub fn present_call(data: &[u8], game_is_32_bit: bool) -> Option<(u64, u32)> {
    let size = if game_is_32_bit { 4 } else { 8 };
    let mut chain = [0; 8];
    chain[..size].copy_from_slice(data.get(..size)?);
    let flags = data.get(size..size + 4)?.try_into().ok()?;
    Some((u64::from_le_bytes(chain), u32::from_le_bytes(flags)))
}

/// A present that only asks whether the window is visible (`DXGI_PRESENT_TEST`)
/// shows no frame.
pub const PRESENT_TEST: u32 = 1;

/// The swapchain that draws the game: of those still presenting, the one with
/// the most frames in the last second. Counting them together would add up the
/// rates of a game and its second window.
pub fn main_chain(chains: &HashMap<u64, VecDeque<i64>>) -> Option<u64> {
    let latest = chains.values().filter_map(VecDeque::back).max()?;
    chains
        .iter()
        .map(|(&chain, presents)| {
            let recent = presents.iter().rev();
            (recent.take_while(|&&at| latest - at < SECOND).count(), chain)
        })
        .max()
        .map(|(_, chain)| chain)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_a_steady_rate_and_its_stutters() {
        assert_eq!(frame_stats(&[]), None);
        assert_eq!(frame_stats(&[5]), None);

        // 100 frames per second.
        let steady: Vec<i64> = (0..300).map(|i| i * 100_000).collect();
        let stats = frame_stats(&steady).unwrap();
        assert_eq!((stats.fps.round(), stats.low.round()), (100.0, 100.0));

        // The same with some 50 ms hitches long before the last second.
        let mut time = 0;
        let stutter: Vec<i64> = (0..300)
            .map(|i| {
                time += if i % 40 == 1 && i < 150 { 500_000 } else { 100_000 };
                time
            })
            .collect();
        let stats = frame_stats(&stutter).unwrap();
        assert_eq!((stats.fps.round(), stats.low.round()), (100.0, 20.0));
    }

    #[test]
    fn reads_presents_and_picks_the_game_window() {
        let mut data = [0; 16];
        data[0] = 7;
        data[8] = 1;
        assert_eq!(present_call(&data, false), Some((7, PRESENT_TEST)));
        data[4] = 2;
        assert_eq!(present_call(&data, true), Some((7, 2)));
        assert_eq!(present_call(&data[..10], false), None);

        let every = |step: i64, until: i64| -> VecDeque<i64> {
            (0..until / step).map(|i| i * step).collect()
        };
        let mut chains = HashMap::new();
        assert_eq!(main_chain(&chains), None);
        // A swapchain the game dropped, a second window and the game.
        chains.insert(1, every(10_000, 3 * SECOND));
        chains.insert(2, every(1_000_000, 8 * SECOND));
        chains.insert(3, every(100_000, 8 * SECOND));
        assert_eq!(main_chain(&chains), Some(3));
    }

    #[test]
    fn very_slow_games_still_get_a_figure() {
        let stats = frame_stats(&[0, 2 * SECOND]).unwrap();
        assert_eq!(stats.fps, 0.5);
    }
}
