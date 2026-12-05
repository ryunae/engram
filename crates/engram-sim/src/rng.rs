//! 시드로 정해지는 난수. 같은 시드는 같은 수열을 낸다.

pub struct Rng(u64);

impl Rng {
    /// 시드의 글(`7`, `1:A2`)을 FNV-1a 로 줄여 시작값으로 쓴다.
    pub fn new(seed: impl std::fmt::Display) -> Rng {
        Rng(seed.to_string().bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)))
    }

    /// splitmix64.
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// `random()`: [0, 1).
    pub fn random(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// [0, n).
    pub fn below(&mut self, n: usize) -> usize {
        (self.random() * n as f64) as usize
    }

    /// `randint(lo, hi)`: 양 끝 포함.
    pub fn randint(&mut self, lo: i64, hi: i64) -> i64 {
        lo + self.below((hi - lo + 1) as usize) as i64
    }

    pub fn choice<T: Clone>(&mut self, xs: &[T]) -> T {
        xs[self.below(xs.len())].clone()
    }

    /// `sample(xs, 2)`: 서로 다른 자리의 둘.
    pub fn pair<T: Clone>(&mut self, xs: &[T]) -> (T, T) {
        let i = self.below(xs.len());
        let j = self.below(xs.len() - 1);
        (xs[i].clone(), xs[if j >= i { j + 1 } else { j }].clone())
    }

    /// `expovariate(rate)`.
    pub fn expovariate(&mut self, rate: f64) -> f64 {
        -(1.0 - self.random()).ln() / rate
    }

    /// `choices(xs, cum_weights=cum)[0]`.
    pub fn weighted<'x, T>(&mut self, xs: &'x [T], cum: &[f64]) -> &'x T {
        let r = self.random() * cum[cum.len() - 1];
        &xs[cum.partition_point(|&c| c <= r).min(xs.len() - 1)]
    }
}

#[cfg(test)]
mod tests {
    use super::Rng;

    #[test]
    fn same_seed_same_numbers() {
        let take = |s: &str| {
            let mut r = Rng::new(s);
            (0..5).map(|_| r.below(1000)).collect::<Vec<_>>()
        };
        assert_eq!(take("1:A2"), take("1:A2"));
        assert_ne!(take("1:A2"), take("1:A3"));
        let mut r = Rng::new(3);
        assert!((0..1000).all(|_| (1..=28).contains(&r.randint(1, 28))));
        assert!((0..1000).all(|_| {
            let (a, b) = r.pair(&[1, 2, 3]);
            a != b
        }));
        let mean = (0..20000).map(|_| r.expovariate(0.5)).sum::<f64>() / 20000.0;
        assert!((mean - 2.0).abs() < 0.1, "{mean}");
        let cum = [1.0, 1.5, 1.75];
        let hits = (0..10000).filter(|_| *r.weighted(&["a", "b", "c"], &cum) == "a").count();
        assert!((5400..6000).contains(&hits), "{hits}");
    }
}
