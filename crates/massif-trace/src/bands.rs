//! A pass over the image cut into jobs short enough for the interface's
//! frames to come in between: the graphics card does one job after the
//! other, whole.

/// Rows of the image a workgroup covers: a band is of whole ones.
pub const GROUP: u32 = 8;

/// What a job is part of, and the workgroups' rows it covers: given back to
/// [`crate::Engine::took`] with the time it took.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    pub(crate) pass: usize,
    pub(crate) from: u32,
    pub(crate) rows: u32,
}

/// What a row of workgroups of a pass takes, in milliseconds, as last
/// measured.
#[derive(Default)]
pub struct Costs {
    rows: Vec<f32>,
}

/// The bands of a pass at most: when another program keeps the graphics
/// card, all takes longer whatever its size.
const MOST: u32 = 48;

impl Costs {
    /// The bands of a pass of `rows` rows, none expected to take over
    /// `budget`; `guess` is what a row not measured yet may take.
    pub fn cut(&mut self, rows: u32, budget: f32, guess: f32) -> Vec<(u32, u32)> {
        if self.rows.len() != rows as usize {
            self.rows = vec![guess; rows as usize];
        }
        let least = rows.div_ceil(MOST);
        let (mut bands, mut from, mut sum) = (Vec::new(), 0, 0.0);
        for k in 0..rows {
            let c = self.rows[k as usize];
            if k - from >= least && sum + c > budget {
                bands.push((from, k - from));
                (from, sum) = (k, 0.0);
            }
            sum += c;
        }
        if from < rows {
            bands.push((from, rows - from));
        }
        bands
    }

    /// Slower than before, maybe something else was drawn meanwhile: only
    /// partly believed.
    pub fn measured(&mut self, from: u32, rows: u32, ms: f32) {
        let now = ms / rows.max(1) as f32;
        // The rows keep their shares of what was expected of them all.
        let range = from as usize..(from + rows) as usize;
        let Some(of) = self.rows.get_mut(range) else { return };
        let before = of.iter().sum::<f32>() / rows.max(1) as f32;
        let next = if now > before { before * 0.6 + now * 0.4 } else { before * 0.3 + now * 0.7 };
        for c in of {
            *c = (*c * 0.5 + before * 0.5) * next / before.max(1e-6);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bands_cover_every_row_and_come_to_the_budget() {
        // The last rows are ten times the work of the first.
        let real = |k: u32| if k < 60 { 0.05 } else { 0.5 };
        let mut costs = Costs::default();
        for _ in 0..30 {
            let bands = costs.cut(90, 6.0, 0.3);
            assert_eq!(bands.iter().fold(0, |at, b| { assert_eq!(b.0, at); at + b.1 }), 90);
            for (from, rows) in bands {
                costs.measured(from, rows, (from..from + rows).map(real).sum());
            }
        }
        let bands = costs.cut(90, 6.0, 0.3);
        let longest = bands.iter().map(|b| (b.0..b.0 + b.1).map(real).sum::<f32>()).fold(0.0, f32::max);
        assert!(longest < 8.0, "{longest} ms, {bands:?}");
        assert!(bands.len() <= 5, "{bands:?}");
    }
}
